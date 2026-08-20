#!/usr/bin/env python3
"""Deterministic OpenSpec lifecycle gates and local evidence receipts."""

from __future__ import annotations

import argparse
import contextlib
import datetime as dt
import fcntl
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any, Dict, Iterator, List, Optional, Sequence, Set, Tuple


STAGES = ("proposed", "specced", "planned", "testing", "implementing", "verifying", "archived")
CONTROL_VERSION = 2
NAME_RE = re.compile(r"^[a-z0-9][a-z0-9._-]*$")
HASH_RE = re.compile(r"^[0-9a-f]{64}$")
TASK_PREFIX_RE = re.compile(r"^\s*[-*]\s+\[")
TASK_RE = re.compile(r"^\s*[-*]\s+\[([ xX])\]\s+(\S(?:.*\S)?)\s*$")
REQUIREMENT_RE = re.compile(r"^(#{3,6})\s+Requirement:\s*(\S.*)$", re.IGNORECASE)
SCENARIO_RE = re.compile(r"^(#{4,6})\s+Scenario:\s*(\S.*)$", re.IGNORECASE)
DELTA_RE = re.compile(r"^##\s+(ADDED|MODIFIED|REMOVED)\s+Requirements\s*$", re.IGNORECASE)
STEP_RE = re.compile(r"^\s*(?:[-*]\s+)?(?:\*\*)?(Given|When|Then)(?:\*\*)?\b", re.IGNORECASE)
EXCLUDED_PARTS = {".git", ".openspec", "__pycache__"}


class OpsxError(Exception):
    pass


def canonical(value: Any) -> bytes:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode("utf-8")


def digest(value: Any) -> str:
    return hashlib.sha256(canonical(value)).hexdigest()


def now() -> str:
    return dt.datetime.now(dt.timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z")


def is_int(value: Any) -> bool:
    return isinstance(value, int) and not isinstance(value, bool)


def validate_name(value: str, label: str = "name") -> str:
    if not isinstance(value, str) or not NAME_RE.fullmatch(value):
        raise OpsxError(f"invalid {label} {value!r}; use lowercase letters, digits, '.', '_' or '-'")
    return value


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as exc:
        raise OpsxError(f"cannot read {path}: {exc}") from exc


def file_digest(path: Path) -> str:
    try:
        hasher = hashlib.sha256()
        with path.open("rb") as handle:
            for chunk in iter(lambda: handle.read(1024 * 1024), b""):
                hasher.update(chunk)
        return hasher.hexdigest()
    except OSError as exc:
        raise OpsxError(f"cannot hash {path}: {exc}") from exc


class Context:
    def __init__(self, root: Path):
        try:
            self.root = root.resolve(strict=True)
        except OSError as exc:
            raise OpsxError(f"invalid project root {root}: {exc}") from exc
        if not self.root.is_dir():
            raise OpsxError(f"project root is not a directory: {self.root}")
        self.control = self.root / ".openspec"
        legacy = self.root / "openspec"
        alternate = self.root / "ai" / "openspec"
        self.content = alternate if alternate.exists() and not legacy.exists() else legacy

    def contained(self, path: Path, *, reject_symlinks: bool = True) -> Path:
        lexical = path if path.is_absolute() else self.root / path
        try:
            relative = lexical.relative_to(self.root)
        except ValueError as exc:
            raise OpsxError(f"path escapes project root: {path}") from exc
        current = self.root
        for part in relative.parts:
            if part in {"", ".", ".."}:
                raise OpsxError(f"unsafe project path: {path}")
            current = current / part
            if reject_symlinks and current.is_symlink():
                raise OpsxError(f"symlink is not allowed in authority path: {current}")
        try:
            resolved = lexical.resolve(strict=False)
            resolved.relative_to(self.root)
        except (OSError, ValueError) as exc:
            raise OpsxError(f"path resolves outside project root: {path}") from exc
        return lexical

    def change_dir(self, change: str) -> Path:
        return self.contained(self.content / "changes" / change)

    def state_path(self, change: str) -> Path:
        return self.contained(self.control / "state" / f"{change}.json")

    @property
    def policy_path(self) -> Path:
        return self.contained(self.control / "policy.json")

    def relative(self, path: Path) -> str:
        checked = self.contained(path)
        return checked.relative_to(self.root).as_posix()


def load_json(ctx: Context, path: Path) -> Dict[str, Any]:
    path = ctx.contained(path)
    try:
        value = json.loads(read_text(path))
    except FileNotFoundError as exc:
        raise OpsxError(f"missing control file: {path}") from exc
    except json.JSONDecodeError as exc:
        raise OpsxError(f"invalid JSON in {path}: {exc}") from exc
    if not isinstance(value, dict):
        raise OpsxError(f"expected JSON object in {path}")
    return value


def write_json(ctx: Context, path: Path, value: Dict[str, Any]) -> None:
    path = ctx.contained(path)
    parent = ctx.contained(path.parent)
    try:
        parent.mkdir(parents=True, exist_ok=True)
        ctx.contained(parent)
        if path.is_symlink():
            raise OpsxError(f"refusing to replace symlink: {path}")
        descriptor, temporary_raw = tempfile.mkstemp(prefix=f".{path.name}.", suffix=".tmp", dir=str(parent))
        temporary = Path(temporary_raw)
        try:
            payload = json.dumps(value, indent=2, sort_keys=True) + "\n"
            with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
                handle.write(payload)
                handle.flush()
                os.fsync(handle.fileno())
            os.replace(temporary, path)
            directory_fd = os.open(parent, os.O_RDONLY)
            try:
                os.fsync(directory_fd)
            finally:
                os.close(directory_fd)
        finally:
            if temporary.exists():
                temporary.unlink()
    except OpsxError:
        raise
    except OSError as exc:
        raise OpsxError(f"cannot write {path}: {exc}") from exc


def fsync_directory(path: Path) -> None:
    try:
        descriptor = os.open(path, os.O_RDONLY)
        try:
            os.fsync(descriptor)
        finally:
            os.close(descriptor)
    except OSError as exc:
        raise OpsxError(f"cannot sync directory {path}: {exc}") from exc


def unlink_synced(path: Path) -> None:
    try:
        path.unlink()
    except OSError as exc:
        raise OpsxError(f"cannot remove {path}: {exc}") from exc
    try:
        fsync_directory(path.parent)
    except OpsxError:
        # A stale journal after a crash is safe: recovery recognizes committed state.
        pass


@contextlib.contextmanager
def control_lock(ctx: Context) -> Iterator[None]:
    lock_path = ctx.contained(ctx.control / "lock")
    try:
        lock_path.parent.mkdir(parents=True, exist_ok=True)
        ctx.contained(lock_path.parent)
        flags = os.O_RDWR | os.O_CREAT
        if hasattr(os, "O_NOFOLLOW"):
            flags |= os.O_NOFOLLOW
        descriptor = os.open(lock_path, flags, 0o600)
        with os.fdopen(descriptor, "r+") as handle:
            fcntl.flock(handle.fileno(), fcntl.LOCK_EX)
            yield
            fcntl.flock(handle.fileno(), fcntl.LOCK_UN)
    except OpsxError:
        raise
    except OSError as exc:
        raise OpsxError(f"cannot lock OpenSpec control plane: {exc}") from exc


def default_policy() -> Dict[str, Any]:
    return {
        "version": CONTROL_VERSION,
        "trust_mode": "local-advisory",
        "required_approvals": {
            "specced": ["product"],
            "planned": ["technical"],
            "testing": [],
            "implementing": [],
            "verifying": [],
            "archived": ["reviewer"],
        },
        "checks": [
            {
                "id": "test",
                "command": ["python3", "-m", "unittest", "discover", "-s", "tests"],
                "required_for": ["verifying", "archived"],
                "paths": ["*.py", "src/**", "test/**", "tests/**"],
                "environment": [],
                "timeout_seconds": 300,
                "max_output_bytes": 1048576,
            }
        ],
    }


def validate_pattern(pattern: str, check_id: str) -> None:
    path = Path(pattern)
    if path.is_absolute() or ".." in path.parts or "\\" in pattern or not pattern or "\x00" in pattern:
        raise OpsxError(f"check {check_id!r} has unsafe path pattern: {pattern!r}")
    if any(character in pattern for character in "[]{}"):
        raise OpsxError(f"check {check_id!r} uses unsupported glob syntax: {pattern!r}")
    if any("**" in part and part != "**" for part in Path(pattern).parts):
        raise OpsxError(f"check {check_id!r} requires '**' to be a complete path segment: {pattern!r}")


def load_policy(ctx: Context) -> Dict[str, Any]:
    policy = load_json(ctx, ctx.policy_path)
    if set(policy) != {"version", "trust_mode", "required_approvals", "checks"}:
        raise OpsxError("policy fields must be exactly version, trust_mode, required_approvals, and checks")
    if policy.get("version") != CONTROL_VERSION or isinstance(policy.get("version"), bool):
        raise OpsxError(f"policy.version must be {CONTROL_VERSION}")
    if policy.get("trust_mode") != "local-advisory":
        raise OpsxError("policy.trust_mode must be 'local-advisory'; external enforcement belongs in protected CI")
    approvals = policy.get("required_approvals")
    checks = policy.get("checks")
    if not isinstance(approvals, dict) or set(approvals) != set(STAGES[1:]) or not isinstance(checks, list):
        raise OpsxError("policy requires approval arrays for every transition target and a checks array")
    for stage, roles in approvals.items():
        if not isinstance(roles, list) or any(not isinstance(role, str) or not NAME_RE.fullmatch(role) for role in roles):
            raise OpsxError(f"invalid approval policy for {stage!r}")
        if len(set(roles)) != len(roles):
            raise OpsxError(f"duplicate approval role for {stage!r}")
    if not approvals["archived"]:
        raise OpsxError("archived requires at least one approval role")
    seen: Set[str] = set()
    for check in checks:
        if not isinstance(check, dict):
            raise OpsxError("each check must be an object")
        expected = {"id", "command", "required_for", "paths", "environment", "timeout_seconds", "max_output_bytes"}
        if set(check) != expected:
            raise OpsxError(f"check fields must be exactly {sorted(expected)}")
        check_id = check.get("id")
        if not isinstance(check_id, str) or not NAME_RE.fullmatch(check_id) or check_id in seen:
            raise OpsxError(f"invalid or duplicate check id: {check_id!r}")
        seen.add(check_id)
        command = check["command"]
        targets = check["required_for"]
        paths = check["paths"]
        environment = check["environment"]
        if not isinstance(command, list) or not command or any(not isinstance(item, str) or not item for item in command):
            raise OpsxError(f"check {check_id!r} requires a non-empty command array")
        if not isinstance(targets, list) or not targets or any(target not in STAGES for target in targets) or len(set(targets)) != len(targets):
            raise OpsxError(f"check {check_id!r} has invalid required_for stages")
        if not isinstance(paths, list) or not paths or any(not isinstance(item, str) for item in paths):
            raise OpsxError(f"check {check_id!r} requires source paths")
        for pattern in paths:
            validate_pattern(pattern, check_id)
        if not isinstance(environment, list) or any(not isinstance(item, str) or not item or "=" in item for item in environment):
            raise OpsxError(f"check {check_id!r} has invalid environment names")
        if len(set(environment)) != len(environment):
            raise OpsxError(f"check {check_id!r} has duplicate environment names")
        if not is_int(check["timeout_seconds"]) or not 1 <= check["timeout_seconds"] <= 86400:
            raise OpsxError(f"check {check_id!r} timeout_seconds must be 1..86400")
        if not is_int(check["max_output_bytes"]) or not 0 <= check["max_output_bytes"] <= 100 * 1024 * 1024:
            raise OpsxError(f"check {check_id!r} max_output_bytes must be 0..104857600")
    if not any("verifying" in check["required_for"] for check in checks):
        raise OpsxError("at least one executable check must be required for verifying")
    if not any("archived" in check["required_for"] for check in checks):
        raise OpsxError("at least one executable check must be required for archived")
    expected_hash = os.environ.get("OPSX_POLICY_SHA256")
    actual_hash = digest(policy)
    if os.environ.get("OPSX_REQUIRE_POLICY_PIN") == "1" and not expected_hash:
        raise OpsxError("OPSX_REQUIRE_POLICY_PIN=1 but OPSX_POLICY_SHA256 is not set")
    if expected_hash and expected_hash != actual_hash:
        raise OpsxError(f"policy digest {actual_hash} does not match OPSX_POLICY_SHA256")
    return policy


def event_digest(event: Dict[str, Any]) -> str:
    return digest({key: value for key, value in event.items() if key != "event_digest"})


def validate_state(state: Dict[str, Any], change: str) -> None:
    expected = {"version", "change", "stage", "registered_tests", "history", "archive_path"}
    if set(state) != expected or state.get("version") != CONTROL_VERSION or isinstance(state.get("version"), bool):
        raise OpsxError(f"invalid state schema for {change}")
    if state.get("change") != change or state.get("stage") not in STAGES:
        raise OpsxError(f"invalid state identity for {change}")
    tests = state.get("registered_tests")
    history = state.get("history")
    if not isinstance(tests, list) or tests != sorted(set(tests)) or any(not isinstance(item, str) or not item for item in tests):
        raise OpsxError(f"invalid registered tests for {change}")
    if not isinstance(history, list):
        raise OpsxError(f"invalid history for {change}")
    previous_stage = "proposed"
    previous_digest: Optional[str] = None
    for index, event in enumerate(history, start=1):
        fields = {"sequence", "from", "to", "actor", "gate_digest", "previous_event_digest", "recorded_at", "event_digest"}
        if not isinstance(event, dict) or set(event) != fields:
            raise OpsxError(f"invalid history event {index} for {change}")
        target_index = STAGES.index(previous_stage) + 1
        if (
            event.get("sequence") != index
            or isinstance(event.get("sequence"), bool)
            or event.get("from") != previous_stage
            or target_index >= len(STAGES)
            or event.get("to") != STAGES[target_index]
            or not isinstance(event.get("actor"), str)
            or not event["actor"].strip()
            or not isinstance(event.get("recorded_at"), str)
            or event.get("previous_event_digest") != previous_digest
            or not isinstance(event.get("gate_digest"), str)
            or not HASH_RE.fullmatch(event["gate_digest"])
            or event.get("event_digest") != event_digest(event)
        ):
            raise OpsxError(f"invalid history chain at event {index} for {change}")
        previous_stage = event["to"]
        previous_digest = event["event_digest"]
    if state["stage"] != previous_stage:
        raise OpsxError(f"state stage does not match history for {change}")
    archive_path = state["archive_path"]
    if state["stage"] == "archived":
        if not isinstance(archive_path, str) or not archive_path:
            raise OpsxError(f"archived state lacks archive_path for {change}")
    elif archive_path is not None:
        raise OpsxError(f"active state has archive_path for {change}")


def load_state(ctx: Context, change: str) -> Dict[str, Any]:
    state = load_json(ctx, ctx.state_path(change))
    validate_state(state, change)
    for raw in state["registered_tests"]:
        project_path(ctx, raw)
    if state["archive_path"]:
        project_path(ctx, state["archive_path"])
    return state


def project_path(ctx: Context, raw: str) -> Path:
    if not isinstance(raw, str) or not raw or Path(raw).is_absolute() or ".." in Path(raw).parts:
        raise OpsxError(f"unsafe project path: {raw!r}")
    return ctx.contained(ctx.root / raw)


def strip_markdown_noise(text: str) -> List[str]:
    text = re.sub(r"<!--.*?-->", "", text, flags=re.DOTALL)
    lines: List[str] = []
    fence: Optional[str] = None
    for line in text.splitlines():
        marker = re.match(r"^\s*(```+|~~~+)", line)
        if marker:
            token = marker.group(1)[0]
            if fence is None:
                fence = token
            elif fence == token:
                fence = None
            continue
        if fence is None:
            lines.append(line)
    return lines


def meaningful(path: Path) -> bool:
    if not path.is_file():
        return False
    stripped = "\n".join(strip_markdown_noise(read_text(path))).strip()
    lowered = stripped.lower()
    return len(stripped) >= 20 and "todo:" not in lowered and "<describe" not in lowered and "<measurable" not in lowered


def spec_files(ctx: Context, change: str) -> List[Path]:
    directory = ctx.contained(ctx.change_dir(change) / "specs")
    if not directory.exists():
        return []
    paths = []
    try:
        for path in directory.rglob("*.md"):
            checked = ctx.contained(path)
            if checked.is_file():
                paths.append(checked)
    except OSError as exc:
        raise OpsxError(f"cannot enumerate specs for {change}: {exc}") from exc
    return sorted(paths, key=ctx.relative)


def validate_spec(ctx: Context, path: Path) -> List[str]:
    errors: List[str] = []
    lines = strip_markdown_noise(read_text(path))
    headings: List[Tuple[int, int, str]] = []
    for index, line in enumerate(lines):
        match = re.match(r"^(#{1,6})\s+(\S.*)$", line)
        if match:
            headings.append((index, len(match.group(1)), match.group(2)))
    if not any(DELTA_RE.match(line) for line in lines):
        errors.append(f"{ctx.relative(path)} has no ADDED/MODIFIED/REMOVED Requirements section")
    requirements = [(index, REQUIREMENT_RE.match(line)) for index, line in enumerate(lines) if REQUIREMENT_RE.match(line)]
    if not requirements:
        errors.append(f"{ctx.relative(path)} has no Requirement section")
        return errors
    for start, requirement_match in requirements:
        requirement_level = len(requirement_match.group(1))
        title = requirement_match.group(2)
        enclosing_boundary = next((heading for heading in reversed(headings) if heading[0] < start and heading[1] <= 2), None)
        if (
            enclosing_boundary is None
            or enclosing_boundary[1] != 2
            or not re.fullmatch(r"(?:ADDED|MODIFIED|REMOVED)\s+Requirements", enclosing_boundary[2], re.IGNORECASE)
        ):
            errors.append(f"{ctx.relative(path)} requirement {title!r} is outside a delta Requirements section")
        end = next((index for index, level, _ in headings if index > start and level <= requirement_level), len(lines))
        scenarios = [(index, SCENARIO_RE.match(lines[index])) for index in range(start + 1, end) if SCENARIO_RE.match(lines[index])]
        if not scenarios:
            errors.append(f"{ctx.relative(path)} requirement {title!r} has no Scenario")
            continue
        for scenario_start, scenario_match in scenarios:
            scenario_level = len(scenario_match.group(1))
            scenario_end = next((index for index, level, _ in headings if index > scenario_start and index < end and level <= scenario_level), end)
            steps = {match.group(1).lower() for line in lines[scenario_start:scenario_end] if (match := STEP_RE.match(line))}
            scenario_title = scenario_match.group(2)
            for required_step in ("given", "when", "then"):
                if required_step not in steps:
                    errors.append(f"{ctx.relative(path)} scenario {scenario_title!r} has no {required_step.title()} step")
    return errors


def parse_tasks(path: Path) -> Tuple[List[str], List[str]]:
    tasks: List[str] = []
    errors: List[str] = []
    for number, line in enumerate(strip_markdown_noise(read_text(path)), start=1):
        if not TASK_PREFIX_RE.match(line):
            continue
        match = TASK_RE.match(line)
        if not match:
            errors.append(f"malformed task checkbox at line {number}")
        else:
            tasks.append(match.group(1).lower())
    return tasks, errors


def artifact_paths(ctx: Context, change: str, target: str) -> List[Path]:
    directory = ctx.change_dir(change)
    paths = [ctx.contained(directory / "proposal.md")]
    if STAGES.index(target) >= STAGES.index("specced"):
        paths.extend(spec_files(ctx, change))
    if STAGES.index(target) >= STAGES.index("planned"):
        paths.extend([ctx.contained(directory / "design.md"), ctx.contained(directory / "tasks.md")])
    return sorted(set(paths), key=ctx.relative)


def validate_artifacts(ctx: Context, change: str, target: str, state: Dict[str, Any]) -> List[str]:
    errors: List[str] = []
    directory = ctx.change_dir(change)
    proposal = ctx.contained(directory / "proposal.md")
    if not meaningful(proposal):
        errors.append(f"missing or placeholder artifact: {ctx.relative(proposal)}")
    if STAGES.index(target) >= STAGES.index("specced"):
        specs = spec_files(ctx, change)
        if not specs:
            errors.append("at least one specs/**/*.md file is required")
        for path in specs:
            errors.extend(validate_spec(ctx, path))
    if STAGES.index(target) >= STAGES.index("planned"):
        design = ctx.contained(directory / "design.md")
        tasks_path = ctx.contained(directory / "tasks.md")
        if not meaningful(design):
            errors.append(f"missing or placeholder artifact: {ctx.relative(design)}")
        if not tasks_path.is_file():
            errors.append(f"missing tasks: {ctx.relative(tasks_path)}")
        else:
            tasks, task_errors = parse_tasks(tasks_path)
            errors.extend(f"{ctx.relative(tasks_path)}: {error}" for error in task_errors)
            if not tasks:
                errors.append(f"no valid tasks in {ctx.relative(tasks_path)}")
    if STAGES.index(target) >= STAGES.index("testing"):
        if not state["registered_tests"]:
            errors.append("at least one test file must be registered")
        for raw in state["registered_tests"]:
            path = project_path(ctx, raw)
            if not path.is_file():
                errors.append(f"registered test does not exist: {raw}")
    if STAGES.index(target) >= STAGES.index("verifying"):
        tasks_path = ctx.contained(directory / "tasks.md")
        if tasks_path.is_file():
            tasks, _ = parse_tasks(tasks_path)
            if any(marker == " " for marker in tasks):
                errors.append("tasks.md contains incomplete tasks")
    return errors


def glob_regex(pattern: str) -> re.Pattern[str]:
    output = "^"
    index = 0
    while index < len(pattern):
        character = pattern[index]
        if character == "*":
            if index + 1 < len(pattern) and pattern[index + 1] == "*":
                index += 1
                if index + 1 < len(pattern) and pattern[index + 1] == "/":
                    index += 1
                    output += "(?:.*/)?"
                else:
                    output += ".*"
            else:
                output += "[^/]*"
        elif character == "?":
            output += "[^/]"
        else:
            output += re.escape(character)
        index += 1
    return re.compile(output + "$")


def matching_files(ctx: Context, patterns: Sequence[str]) -> List[Path]:
    compiled = [glob_regex(pattern) for pattern in patterns]
    files: Dict[str, Path] = {}
    try:
        for directory, names, filenames in os.walk(ctx.root, followlinks=False):
            directory_path = Path(directory)
            names[:] = sorted(
                name for name in names
                if name not in EXCLUDED_PARTS and not (directory_path / name).is_symlink()
            )
            for filename in sorted(filenames):
                path = directory_path / filename
                if path.is_symlink() or path.suffix in {".pyc", ".pyo"}:
                    continue
                checked = ctx.contained(path)
                raw = ctx.relative(checked)
                if any(pattern.fullmatch(raw) for pattern in compiled):
                    files[raw] = checked
    except OSError as exc:
        raise OpsxError(f"cannot enumerate check source: {exc}") from exc
    return [files[key] for key in sorted(files)]


def source_manifest(ctx: Context, check: Dict[str, Any]) -> List[List[str]]:
    return [[ctx.relative(path), file_digest(path)] for path in matching_files(ctx, check["paths"])]


def executable_identity(ctx: Context, command: Sequence[str]) -> Dict[str, str]:
    raw = command[0]
    if "/" in raw:
        candidate = Path(raw)
        candidate = candidate if candidate.is_absolute() else ctx.root / candidate
        resolved = str(candidate.resolve(strict=False))
    else:
        search_parts = []
        for entry in os.environ.get("PATH", os.defpath).split(os.pathsep):
            base = Path(entry or ".")
            search_parts.append(str(base if base.is_absolute() else (ctx.root / base).resolve(strict=False)))
        resolved = shutil.which(raw, path=os.pathsep.join(search_parts))
    if not resolved:
        return {"path": "", "sha256": ""}
    path = Path(resolved).resolve()
    return {"path": str(path), "sha256": file_digest(path) if path.is_file() else ""}


def environment_identity(check: Dict[str, Any]) -> Dict[str, Optional[str]]:
    names = sorted(set(check["environment"] + ["PATH"]))
    return {name: os.environ.get(name) for name in names}


def required_checks(policy: Dict[str, Any], target: str) -> List[Dict[str, Any]]:
    return [check for check in policy["checks"] if target in check["required_for"]]


def check_receipt_path(ctx: Context, change: str, target: str, check_id: str) -> Path:
    return ctx.contained(ctx.control / "checks" / change / target / f"{check_id}.json")


def validate_check_receipt(receipt: Dict[str, Any], change: str, target: str, state: Dict[str, Any], check: Dict[str, Any], expected: Dict[str, Any]) -> Optional[str]:
    fields = {
        "version", "change", "target", "state", "check", "command", "source_manifest", "source_digest", "executable",
        "environment_digest", "exit_code", "timed_out", "source_changed_during_check", "stdout_sha256",
        "stderr_sha256", "stdout_bytes", "stderr_bytes", "output_read_error", "started_at", "completed_at",
    }
    if set(receipt) != fields or receipt.get("version") != CONTROL_VERSION or isinstance(receipt.get("version"), bool):
        return "invalid receipt schema"
    if (
        receipt.get("change") != change
        or receipt.get("target") != target
        or receipt.get("state") != state_binding(state)
        or receipt.get("check") != check["id"]
        or receipt.get("command") != check["command"]
    ):
        return "receipt identity or command changed"
    if receipt.get("source_manifest") != expected["source_manifest"] or receipt.get("source_digest") != expected["source_digest"]:
        return "source changed"
    if receipt.get("executable") != expected["executable"] or receipt.get("environment_digest") != expected["environment_digest"]:
        return "execution environment changed"
    if not is_int(receipt.get("exit_code")) or receipt["exit_code"] != 0 or receipt.get("timed_out") is not False:
        return "check did not pass"
    if receipt.get("source_changed_during_check") is not False:
        return "check mutated scoped source"
    if receipt.get("output_read_error") is not False:
        return "check output could not be read completely"
    if not all(isinstance(receipt.get(field), str) and HASH_RE.fullmatch(receipt[field]) for field in ("stdout_sha256", "stderr_sha256")):
        return "invalid output digest"
    if not all(is_int(receipt.get(field)) and receipt[field] >= 0 for field in ("stdout_bytes", "stderr_bytes")):
        return "invalid output length"
    if not all(isinstance(receipt.get(field), str) and receipt[field] for field in ("started_at", "completed_at")):
        return "invalid timestamps"
    return None


def check_snapshot(ctx: Context, check: Dict[str, Any]) -> Dict[str, Any]:
    manifest = source_manifest(ctx, check)
    return {
        "source_manifest": manifest,
        "source_digest": digest(manifest),
        "executable": executable_identity(ctx, check["command"]),
        "environment_digest": digest(environment_identity(check)),
    }


def validated_check_evidence(ctx: Context, change: str, target: str, policy: Dict[str, Any], state: Dict[str, Any]) -> Tuple[Dict[str, str], List[str]]:
    evidence: Dict[str, str] = {}
    errors: List[str] = []
    for check in required_checks(policy, target):
        try:
            receipt = load_json(ctx, check_receipt_path(ctx, change, target, check["id"]))
        except OpsxError:
            errors.append(f"missing check receipt: {check['id']}")
            continue
        reason = validate_check_receipt(receipt, change, target, state, check, check_snapshot(ctx, check))
        if reason:
            errors.append(f"invalid check receipt {check['id']!r}: {reason}")
        else:
            evidence[check["id"]] = digest(receipt)
    return evidence, errors


def state_binding(state: Dict[str, Any]) -> Dict[str, Any]:
    return {
        "stage": state["stage"],
        "history_tip": state["history"][-1]["event_digest"] if state["history"] else None,
        "registered_tests": state["registered_tests"],
    }


def artifact_manifest(ctx: Context, change: str, target: str) -> Dict[str, str]:
    return {ctx.relative(path): file_digest(path) for path in artifact_paths(ctx, change, target) if path.is_file()}


def gate_payload(
    ctx: Context,
    change: str,
    target: str,
    policy: Dict[str, Any],
    state: Dict[str, Any],
    check_evidence: Dict[str, str],
) -> Dict[str, Any]:
    return {
        "change": change,
        "target": target,
        "artifacts": artifact_manifest(ctx, change, target),
        "policy": digest(policy),
        "state": state_binding(state),
        "checks": check_evidence,
    }


def approval_errors(ctx: Context, change: str, target: str, policy: Dict[str, Any], gate_hash: str) -> List[str]:
    errors: List[str] = []
    directory = ctx.contained(ctx.control / "approvals" / change / target)
    receipts: List[Dict[str, Any]] = []
    if directory.exists():
        try:
            paths = sorted(path for path in directory.iterdir() if path.suffix == ".json")
        except OSError as exc:
            raise OpsxError(f"cannot enumerate approvals: {exc}") from exc
        for path in paths:
            try:
                receipts.append(load_json(ctx, path))
            except OpsxError as exc:
                errors.append(str(exc))
    fields = {"version", "change", "target", "role", "actor", "gate_digest", "note", "recorded_at"}
    for role in policy["required_approvals"][target]:
        valid = any(
            set(receipt) == fields
            and receipt.get("version") == CONTROL_VERSION
            and not isinstance(receipt.get("version"), bool)
            and receipt.get("change") == change
            and receipt.get("target") == target
            and receipt.get("role") == role
            and receipt.get("gate_digest") == gate_hash
            and isinstance(receipt.get("actor"), str)
            and bool(receipt["actor"].strip())
            and isinstance(receipt.get("note"), str)
            and isinstance(receipt.get("recorded_at"), str)
            and bool(receipt["recorded_at"])
            for receipt in receipts
        )
        if not valid:
            errors.append(f"missing or stale local attestation for role {role!r} at {target}")
    return errors


def evaluate_gate(ctx: Context, change: str, target: str, *, include_approvals: bool = True) -> Dict[str, Any]:
    if target not in STAGES[1:]:
        raise OpsxError(f"invalid target stage: {target}")
    policy = load_policy(ctx)
    state = load_state(ctx, change)
    expected_index = STAGES.index(state["stage"]) + 1
    if expected_index >= len(STAGES) or STAGES[expected_index] != target:
        expected = STAGES[expected_index] if expected_index < len(STAGES) else "none"
        raise OpsxError(f"gate target {target} is not next from {state['stage']}; expected {expected}")
    check_evidence, check_errors = validated_check_evidence(ctx, change, target, policy, state)
    payload = gate_payload(ctx, change, target, policy, state, check_evidence)
    gate_hash = digest(payload)
    errors = validate_artifacts(ctx, change, target, state) + check_errors
    if include_approvals:
        errors.extend(approval_errors(ctx, change, target, policy, gate_hash))
    return {"allowed": not errors, "change": change, "target": target, "digest": gate_hash, "errors": errors}


def initial_state(change: str) -> Dict[str, Any]:
    return {
        "version": CONTROL_VERSION,
        "change": change,
        "stage": "proposed",
        "registered_tests": [],
        "history": [],
        "archive_path": None,
    }


def command_init(ctx: Context, args: argparse.Namespace) -> int:
    change = validate_name(args.change, "change")
    if not args.title.strip():
        raise OpsxError("title must not be empty")
    with control_lock(ctx):
        if ctx.state_path(change).exists() or ctx.change_dir(change).exists():
            raise OpsxError(f"change already exists: {change}")
        if not ctx.policy_path.exists():
            write_json(ctx, ctx.policy_path, default_policy())
        else:
            load_policy(ctx)
        directory = ctx.change_dir(change)
        try:
            directory.mkdir(parents=True, exist_ok=False)
            proposal = (
                f"# {args.title}\n\n## Intent\n\n<describe the user-visible outcome>\n\n"
                "## Scope\n\n<describe boundaries and exclusions>\n\n## Success Criteria\n\n- <measurable result>\n"
            )
            proposal_path = ctx.contained(directory / "proposal.md")
            flags = os.O_WRONLY | os.O_CREAT | os.O_EXCL
            if hasattr(os, "O_NOFOLLOW"):
                flags |= os.O_NOFOLLOW
            descriptor = os.open(proposal_path, flags, 0o644)
            with os.fdopen(descriptor, "w", encoding="utf-8") as handle:
                handle.write(proposal)
                handle.flush()
                os.fsync(handle.fileno())
            write_json(ctx, ctx.state_path(change), initial_state(change))
        except Exception:
            if not ctx.state_path(change).exists() and directory.exists():
                shutil.rmtree(directory)
            raise
    print(f"initialized {change} at proposed")
    return 0


def command_status(ctx: Context, args: argparse.Namespace) -> int:
    if args.change:
        changes = [validate_name(args.change, "change")]
    else:
        state_dir = ctx.contained(ctx.control / "state")
        if not state_dir.exists():
            changes = []
        else:
            changes = sorted(path.stem for path in state_dir.iterdir() if path.is_file() and path.suffix == ".json")
    rows = []
    for change in changes:
        state = load_state(ctx, change)
        rows.append({"change": change, "stage": state["stage"], "registered_tests": state["registered_tests"], "archive_path": state["archive_path"]})
    if args.json:
        print(json.dumps(rows, indent=2, sort_keys=True))
    elif not rows:
        print("no OpenSpec changes")
    else:
        for row in rows:
            suffix = f", archive {row['archive_path']}" if row["archive_path"] else ""
            print(f"{row['change']}: {row['stage']} ({len(row['registered_tests'])} registered tests{suffix})")
    return 0


def command_register_test(ctx: Context, args: argparse.Namespace) -> int:
    change = validate_name(args.change, "change")
    with control_lock(ctx):
        state = load_state(ctx, change)
        if STAGES.index(state["stage"]) >= STAGES.index("testing"):
            raise OpsxError("tests must be registered before entering testing")
        path = project_path(ctx, args.path)
        if not path.is_file():
            raise OpsxError(f"test file does not exist: {args.path}")
        raw = ctx.relative(path)
        state["registered_tests"] = sorted(set(state["registered_tests"] + [raw]))
        write_json(ctx, ctx.state_path(change), state)
    print(f"registered test {raw} for {change}")
    return 0


def command_approve(ctx: Context, args: argparse.Namespace) -> int:
    change = validate_name(args.change, "change")
    role = validate_name(args.role, "role")
    if not args.actor.strip():
        raise OpsxError("actor must not be empty")
    with control_lock(ctx):
        policy = load_policy(ctx)
        if role not in policy["required_approvals"][args.target]:
            raise OpsxError(f"role {role!r} is not required for {args.target}")
        result = evaluate_gate(ctx, change, args.target, include_approvals=False)
        if not result["allowed"]:
            print(f"attestation denied: prerequisites for {change} -> {args.target} are incomplete", file=sys.stderr)
            for error in result["errors"]:
                print(f"- {error}", file=sys.stderr)
            return 1
        actor_key = hashlib.sha256(args.actor.encode("utf-8")).hexdigest()[:16]
        receipt = {
            "version": CONTROL_VERSION,
            "change": change,
            "target": args.target,
            "role": role,
            "actor": args.actor,
            "gate_digest": result["digest"],
            "note": args.note or "",
            "recorded_at": now(),
        }
        path = ctx.contained(ctx.control / "approvals" / change / args.target / f"{role}-{actor_key}.json")
        write_json(ctx, path, receipt)
    print(f"recorded local {role} attestation by {args.actor} for {change} -> {args.target} ({result['digest'][:12]})")
    return 0


class OutputCapture:
    def __init__(self, stream: Any, limit: int):
        self.stream = stream.buffer if hasattr(stream, "buffer") else stream
        self.limit = limit
        self.hasher = hashlib.sha256()
        self.total = 0
        self.written = 0
        self.read_error = False

    def consume(self, pipe: Any) -> None:
        try:
            for chunk in iter(lambda: pipe.read(65536), b""):
                self.hasher.update(chunk)
                self.total += len(chunk)
                allowed = min(len(chunk), max(0, self.limit - self.written))
                if allowed:
                    data = chunk[:allowed]
                    try:
                        self.stream.write(data)
                    except TypeError:
                        try:
                            self.stream.write(data.decode("utf-8", errors="replace"))
                        except (OSError, TypeError, ValueError):
                            pass
                    except (OSError, ValueError):
                        pass
                    self.written += allowed
        except OSError:
            self.read_error = True
        finally:
            pipe.close()


def execute_check(ctx: Context, check: Dict[str, Any], target: str, state: Dict[str, Any]) -> Dict[str, Any]:
    started = now()
    before = check_snapshot(ctx, check)
    command = check["command"]
    execution_command = [before["executable"]["path"] or command[0]] + command[1:]
    print(f"running {check['id']}: {json.dumps(command)}", flush=True)
    stdout_capture = OutputCapture(sys.stdout, check["max_output_bytes"])
    stderr_capture = OutputCapture(sys.stderr, check["max_output_bytes"])
    timed_out = False
    deadline = time.monotonic() + check["timeout_seconds"]
    try:
        process = subprocess.Popen(execution_command, cwd=ctx.root, stdout=subprocess.PIPE, stderr=subprocess.PIPE, start_new_session=True)
        assert process.stdout is not None and process.stderr is not None
        threads = [
            threading.Thread(target=stdout_capture.consume, args=(process.stdout,), daemon=True),
            threading.Thread(target=stderr_capture.consume, args=(process.stderr,), daemon=True),
        ]
        for thread in threads:
            thread.start()
        try:
            exit_code = process.wait(timeout=max(0.001, deadline - time.monotonic()))
        except subprocess.TimeoutExpired:
            timed_out = True
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            exit_code = process.wait()
        for thread in threads:
            thread.join(timeout=max(0.0, deadline - time.monotonic()))
        if any(thread.is_alive() for thread in threads):
            timed_out = True
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            for thread in threads:
                thread.join(timeout=1.0)
        if any(thread.is_alive() for thread in threads):
            stdout_capture.read_error = True
            stderr_capture.read_error = True
    except OSError as exc:
        message = str(exc).encode("utf-8", errors="replace")
        stderr_capture.hasher.update(message)
        stderr_capture.total += len(message)
        exit_code = 127
    after = check_snapshot(ctx, check)
    return {
        "version": CONTROL_VERSION,
        "change": "",
        "target": target,
        "state": state_binding(state),
        "check": check["id"],
        "command": command,
        "source_manifest": before["source_manifest"],
        "source_digest": before["source_digest"],
        "executable": before["executable"],
        "environment_digest": before["environment_digest"],
        "exit_code": exit_code,
        "timed_out": timed_out,
        "source_changed_during_check": after["source_digest"] != before["source_digest"],
        "stdout_sha256": stdout_capture.hasher.hexdigest(),
        "stderr_sha256": stderr_capture.hasher.hexdigest(),
        "stdout_bytes": stdout_capture.total,
        "stderr_bytes": stderr_capture.total,
        "output_read_error": stdout_capture.read_error or stderr_capture.read_error,
        "started_at": started,
        "completed_at": now(),
    }


def command_run_checks(ctx: Context, args: argparse.Namespace) -> int:
    change = validate_name(args.change, "change")
    with control_lock(ctx):
        state = load_state(ctx, change)
        expected_index = STAGES.index(state["stage"]) + 1
        if expected_index >= len(STAGES) or STAGES[expected_index] != args.target:
            expected = STAGES[expected_index] if expected_index < len(STAGES) else "none"
            raise OpsxError(f"check target {args.target} is not next from {state['stage']}; expected {expected}")
        policy = load_policy(ctx)
        checks = required_checks(policy, args.target)
        if args.check:
            checks = [check for check in checks if check["id"] == args.check]
            if not checks:
                raise OpsxError(f"check {args.check!r} is not required for {args.target}")
        failed = False
        for check in checks:
            receipt = execute_check(ctx, check, args.target, state)
            receipt["change"] = change
            write_json(ctx, check_receipt_path(ctx, change, args.target, check["id"]), receipt)
            passed = (
                receipt["exit_code"] == 0
                and not receipt["timed_out"]
                and not receipt["source_changed_during_check"]
                and not receipt["output_read_error"]
            )
            if receipt["source_changed_during_check"]:
                print(f"check {check['id']}: failed (scoped source changed during execution)")
            elif receipt["timed_out"]:
                print(f"check {check['id']}: failed (timeout)")
            else:
                outcome = "passed" if passed else "failed ({})".format(receipt["exit_code"])
                print(f"check {check['id']}: {outcome}")
            failed = failed or not passed
    if not checks:
        print(f"no checks required for {args.target}")
    return 1 if failed else 0


def command_gate(ctx: Context, args: argparse.Namespace) -> int:
    with control_lock(ctx):
        result = evaluate_gate(ctx, validate_name(args.change, "change"), args.target)
    if args.json:
        print(json.dumps(result, indent=2, sort_keys=True))
    elif result["allowed"]:
        print(f"gate allowed: {result['change']} -> {result['target']} ({result['digest'][:12]})")
    else:
        print(f"gate denied: {result['change']} -> {result['target']} ({result['digest'][:12]})", file=sys.stderr)
        for error in result["errors"]:
            print(f"- {error}", file=sys.stderr)
    return 0 if result["allowed"] else 1


def append_transition(state: Dict[str, Any], target: str, actor: str, gate_hash: str) -> None:
    previous = state["stage"]
    event = {
        "sequence": len(state["history"]) + 1,
        "from": previous,
        "to": target,
        "actor": actor,
        "gate_digest": gate_hash,
        "previous_event_digest": state["history"][-1]["event_digest"] if state["history"] else None,
        "recorded_at": now(),
    }
    event["event_digest"] = event_digest(event)
    state["history"].append(event)
    state["stage"] = target


def archive_change(ctx: Context, change: str, state: Dict[str, Any]) -> None:
    source = ctx.change_dir(change)
    archive_root = ctx.contained(ctx.content / "archive")
    destination = ctx.contained(archive_root / f"{dt.date.today().isoformat()}-{change}")
    if not source.is_dir():
        raise OpsxError(f"active change directory is missing: {source}")
    if destination.exists():
        raise OpsxError(f"archive destination already exists: {destination}")
    journal_path = ctx.contained(ctx.control / "archive-journal" / f"{change}.json")
    journal = {
        "version": CONTROL_VERSION,
        "change": change,
        "source": ctx.relative(source),
        "destination": ctx.relative(destination),
        "phase": "prepared",
    }
    write_json(ctx, journal_path, journal)
    try:
        archive_root.mkdir(parents=True, exist_ok=True)
        ctx.contained(archive_root)
        os.replace(source, destination)
        fsync_directory(source.parent)
        fsync_directory(destination.parent)
        journal["phase"] = "moved"
        write_json(ctx, journal_path, journal)
        state["archive_path"] = ctx.relative(destination)
        write_json(ctx, ctx.state_path(change), state)
        journal["phase"] = "committed"
        write_json(ctx, journal_path, journal)
        unlink_synced(journal_path)
    except Exception as exc:
        try:
            persisted = load_state(ctx, change)
        except OpsxError:
            persisted = None
        if (
            persisted is not None
            and persisted["stage"] == "archived"
            and persisted["archive_path"] == ctx.relative(destination)
            and destination.is_dir()
            and not source.exists()
        ):
            raise OpsxError(f"archive committed but journal cleanup failed ({exc}); run recover {change}") from exc
        try:
            if persisted is not None and persisted["stage"] == "verifying" and destination.exists() and not source.exists():
                os.replace(destination, source)
                fsync_directory(destination.parent)
                fsync_directory(source.parent)
            elif destination.exists() or not source.exists():
                raise OpsxError(f"archive state is ambiguous after failure ({exc}); run recover {change}")
        except OSError as rollback_exc:
            raise OpsxError(f"archive failed ({exc}); rollback failed ({rollback_exc}); run recover {change}") from rollback_exc
        if journal_path.exists():
            unlink_synced(journal_path)
        if isinstance(exc, OpsxError):
            raise
        raise OpsxError(f"archive failed and was rolled back: {exc}") from exc


def command_transition(ctx: Context, args: argparse.Namespace) -> int:
    change = validate_name(args.change, "change")
    if not args.actor.strip():
        raise OpsxError("actor must not be empty")
    with control_lock(ctx):
        state = load_state(ctx, change)
        result = evaluate_gate(ctx, change, args.to)
        if not result["allowed"]:
            print(f"transition denied: {change} -> {args.to}", file=sys.stderr)
            for error in result["errors"]:
                print(f"- {error}", file=sys.stderr)
            return 1
        confirmation = evaluate_gate(ctx, change, args.to)
        if not confirmation["allowed"] or confirmation["digest"] != result["digest"]:
            raise OpsxError("gate inputs changed during transition; retry")
        previous = state["stage"]
        append_transition(state, args.to, args.actor, result["digest"])
        if args.to == "archived":
            archive_change(ctx, change, state)
        else:
            write_json(ctx, ctx.state_path(change), state)
    print(f"transitioned {change}: {previous} -> {args.to} ({result['digest'][:12]})")
    return 0


def command_recover(ctx: Context, args: argparse.Namespace) -> int:
    change = validate_name(args.change, "change")
    with control_lock(ctx):
        journal_path = ctx.contained(ctx.control / "archive-journal" / f"{change}.json")
        journal = load_json(ctx, journal_path)
        if (
            set(journal) != {"version", "change", "source", "destination", "phase"}
            or journal.get("version") != CONTROL_VERSION
            or journal.get("change") != change
            or journal.get("phase") not in {"prepared", "moved", "committed"}
        ):
            raise OpsxError(f"invalid archive journal for {change}")
        source = project_path(ctx, journal["source"])
        destination = project_path(ctx, journal["destination"])
        state = load_state(ctx, change)
        if state["stage"] == "archived" and state["archive_path"] == journal["destination"] and destination.is_dir() and not source.exists():
            unlink_synced(journal_path)
            print(f"completed archive recovery for {change}")
            return 0
        if state["stage"] == "verifying" and destination.is_dir() and not source.exists():
            os.replace(destination, source)
            fsync_directory(destination.parent)
            fsync_directory(source.parent)
            unlink_synced(journal_path)
            print(f"rolled back interrupted archive for {change}")
            return 0
        raise OpsxError("archive journal is ambiguous; inspect source, destination, and state before manual recovery")


def command_policy_digest(ctx: Context, args: argparse.Namespace) -> int:
    policy = load_policy(ctx)
    print(digest(policy))
    return 0


def parser() -> argparse.ArgumentParser:
    result = argparse.ArgumentParser(description=__doc__)
    result.add_argument("--root", default=".", help="project root (default: current directory)")
    commands = result.add_subparsers(dest="command", required=True)
    init = commands.add_parser("init")
    init.add_argument("change")
    init.add_argument("--title", required=True)
    init.set_defaults(handler=command_init)
    status = commands.add_parser("status")
    status.add_argument("change", nargs="?")
    status.add_argument("--json", action="store_true")
    status.set_defaults(handler=command_status)
    register = commands.add_parser("register-test")
    register.add_argument("change")
    register.add_argument("path")
    register.set_defaults(handler=command_register_test)
    approve = commands.add_parser("approve")
    approve.add_argument("change")
    approve.add_argument("--target", required=True, choices=STAGES[1:])
    approve.add_argument("--role", required=True)
    approve.add_argument("--actor", required=True)
    approve.add_argument("--note")
    approve.set_defaults(handler=command_approve)
    checks = commands.add_parser("run-checks")
    checks.add_argument("change")
    checks.add_argument("--target", required=True, choices=STAGES[1:])
    checks.add_argument("--check")
    checks.set_defaults(handler=command_run_checks)
    gate = commands.add_parser("gate")
    gate.add_argument("change")
    gate.add_argument("--target", required=True, choices=STAGES[1:])
    gate.add_argument("--json", action="store_true")
    gate.set_defaults(handler=command_gate)
    transition = commands.add_parser("transition")
    transition.add_argument("change")
    transition.add_argument("--to", required=True, choices=STAGES[1:])
    transition.add_argument("--actor", required=True)
    transition.set_defaults(handler=command_transition)
    recover = commands.add_parser("recover")
    recover.add_argument("change")
    recover.set_defaults(handler=command_recover)
    policy_digest = commands.add_parser("policy-digest")
    policy_digest.set_defaults(handler=command_policy_digest)
    return result


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = parser().parse_args(argv)
    try:
        return args.handler(Context(Path(args.root)), args)
    except OpsxError as exc:
        print(f"opsx: {exc}", file=sys.stderr)
        return 2
    except (OSError, UnicodeError) as exc:
        print(f"opsx: filesystem error: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
