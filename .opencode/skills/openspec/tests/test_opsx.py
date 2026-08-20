import importlib.util
import json
import os
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock


SCRIPT = Path(__file__).parents[1] / "scripts" / "opsx.py"
SPEC = importlib.util.spec_from_file_location("opsx", SCRIPT)
opsx = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(opsx)


class OpsxTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name)
        self.assertEqual(opsx.main(["--root", str(self.root), "init", "change", "--title", "A real change"]), 0)
        proposal = self.root / "openspec/changes/change/proposal.md"
        proposal.write_text("# A real change\n\n## Intent\n\nProvide a measurable behavior.\n\n## Scope\n\nChange only the relevant behavior.\n", encoding="utf-8")

    def tearDown(self):
        self.temporary.cleanup()

    def approve(self, target, role):
        return opsx.main(["--root", str(self.root), "approve", "change", "--target", target, "--role", role, "--actor", "human@example.test"])

    def transition(self, target):
        return opsx.main(["--root", str(self.root), "transition", "change", "--to", target, "--actor", "agent"])

    def write_spec(self):
        specs = self.root / "openspec/changes/change/specs"
        specs.mkdir()
        (specs / "behavior.md").write_text(
            "# Behavior Delta\n\n## ADDED Requirements\n\n### Requirement: Stable behavior\n\n"
            "#### Scenario: Stable result\nGiven an input\nWhen it runs\nThen it is stable\n",
            encoding="utf-8",
        )

    def test_approval_is_bound_to_artifact_digest(self):
        self.write_spec()
        self.assertEqual(self.approve("specced", "product"), 0)
        self.assertEqual(opsx.main(["--root", str(self.root), "gate", "change", "--target", "specced"]), 0)
        proposal = self.root / "openspec/changes/change/proposal.md"
        proposal.write_text(proposal.read_text(encoding="utf-8") + "\nNew scope.\n", encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "gate", "change", "--target", "specced"]), 1)

    def test_full_lifecycle_and_stale_check(self):
        specs = self.root / "openspec/changes/change/specs"
        specs.mkdir()
        (specs / "behavior.md").write_text(
            "# Behavior Delta\n\n## ADDED Requirements\n\n### Requirement: Deterministic behavior\n\n"
            "#### Scenario: Result is stable\nGiven the same input\nWhen the operation runs\nThen the result is identical\n",
            encoding="utf-8",
        )
        self.assertEqual(self.approve("specced", "product"), 0)
        self.assertEqual(self.transition("specced"), 0)

        change = self.root / "openspec/changes/change"
        (change / "design.md").write_text("# Design\n\nUse a deterministic local implementation with explicit state.\n", encoding="utf-8")
        (change / "tasks.md").write_text("# Tasks\n\n- [ ] Add behavior\n", encoding="utf-8")
        self.assertEqual(self.approve("planned", "technical"), 0)
        self.assertEqual(self.transition("planned"), 0)

        tests = self.root / "tests"
        tests.mkdir()
        (tests / "test_behavior.py").write_text("import unittest\n\nclass T(unittest.TestCase):\n    def test_ok(self): self.assertTrue(True)\n", encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "register-test", "change", "tests/test_behavior.py"]), 0)
        self.assertEqual(self.transition("testing"), 0)
        self.assertEqual(self.transition("implementing"), 0)

        (change / "tasks.md").write_text("# Tasks\n\n- [x] Add behavior\n", encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "run-checks", "change", "--target", "verifying"]), 0)
        self.assertEqual(self.transition("verifying"), 0)

        # A verifying receipt cannot satisfy the archive target.
        self.assertEqual(opsx.main(["--root", str(self.root), "gate", "change", "--target", "archived"]), 1)

        test_file = tests / "test_behavior.py"
        test_file.write_text(test_file.read_text(encoding="utf-8") + "\n# changed after receipt\n", encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "gate", "change", "--target", "archived"]), 1)
        self.assertEqual(opsx.main(["--root", str(self.root), "run-checks", "change", "--target", "archived"]), 0)
        self.assertEqual(self.approve("archived", "reviewer"), 0)
        with mock.patch.object(opsx, "unlink_synced", side_effect=opsx.OpsxError("simulated cleanup failure")):
            self.assertEqual(self.transition("archived"), 2)

        state = json.loads((self.root / ".openspec/state/change.json").read_text(encoding="utf-8"))
        self.assertEqual(state["stage"], "archived")
        self.assertEqual(len(state["history"]), 6)
        self.assertFalse((self.root / "openspec/changes/change").exists())
        self.assertTrue((self.root / state["archive_path"]).is_dir())
        self.assertTrue((self.root / ".openspec/archive-journal/change.json").is_file())
        self.assertEqual(opsx.main(["--root", str(self.root), "recover", "change"]), 0)
        self.assertFalse((self.root / ".openspec/archive-journal/change.json").exists())

    def test_attestation_requires_non_approval_prerequisites(self):
        self.assertEqual(self.approve("specced", "product"), 1)
        approvals = self.root / ".openspec/approvals/change/specced"
        self.assertFalse(approvals.exists())

    def test_weakened_policy_and_unpinned_policy_are_rejected(self):
        policy_path = self.root / ".openspec/policy.json"
        policy = json.loads(policy_path.read_text(encoding="utf-8"))
        policy["required_approvals"]["archived"] = []
        policy["checks"] = []
        policy_path.write_text(json.dumps(policy), encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "policy-digest"]), 2)

        policy_path.write_text(json.dumps(opsx.default_policy()), encoding="utf-8")
        with mock.patch.dict(os.environ, {"OPSX_REQUIRE_POLICY_PIN": "1"}, clear=False):
            os.environ.pop("OPSX_POLICY_SHA256", None)
            self.assertEqual(opsx.main(["--root", str(self.root), "policy-digest"]), 2)

    def test_forged_state_without_history_is_rejected(self):
        state_path = self.root / ".openspec/state/change.json"
        state = json.loads(state_path.read_text(encoding="utf-8"))
        state["stage"] = "archived"
        state["archive_path"] = "openspec/archive/forged"
        state_path.write_text(json.dumps(state), encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "status", "change"]), 2)

    def test_fenced_examples_do_not_satisfy_spec(self):
        specs = self.root / "openspec/changes/change/specs"
        specs.mkdir()
        (specs / "behavior.md").write_text(
            "# Delta\n\n## ADDED Requirements\n\n```markdown\n### Requirement: Fake\n"
            "#### Scenario: Fake\nGiven x\nWhen y\nThen z\n```\n",
            encoding="utf-8",
        )
        self.assertEqual(self.approve("specced", "product"), 1)

    def test_malformed_task_is_rejected(self):
        self.write_spec()
        self.assertEqual(self.approve("specced", "product"), 0)
        self.assertEqual(self.transition("specced"), 0)
        change = self.root / "openspec/changes/change"
        (change / "design.md").write_text("# Design\n\nA sufficiently concrete implementation design.\n", encoding="utf-8")
        (change / "tasks.md").write_text("# Tasks\n\n- [x] Complete task\n- [ ]\n", encoding="utf-8")
        self.assertEqual(self.approve("planned", "technical"), 1)

    def test_recursive_scope_is_portable_and_excludes_cache(self):
        nested = self.root / "src/a"
        nested.mkdir(parents=True)
        (nested / "module.py").write_text("VALUE = 1\n", encoding="utf-8")
        cache = nested / "__pycache__"
        cache.mkdir()
        (cache / "module.pyc").write_bytes(b"ignored")
        ctx = opsx.Context(self.root)
        paths = [ctx.relative(path) for path in opsx.matching_files(ctx, ["src/**"])]
        self.assertEqual(paths, ["src/a/module.py"])

    def test_unsafe_policy_glob_is_rejected(self):
        policy_path = self.root / ".openspec/policy.json"
        policy = json.loads(policy_path.read_text(encoding="utf-8"))
        policy["checks"][0]["paths"] = ["../outside/**"]
        policy_path.write_text(json.dumps(policy), encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "policy-digest"]), 2)

    def test_ambiguous_recursive_glob_is_rejected(self):
        policy_path = self.root / ".openspec/policy.json"
        policy = json.loads(policy_path.read_text(encoding="utf-8"))
        policy["checks"][0]["paths"] = ["src/**.py"]
        policy_path.write_text(json.dumps(policy), encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "policy-digest"]), 2)

    def test_requirement_must_be_inside_delta_section(self):
        specs = self.root / "openspec/changes/change/specs"
        specs.mkdir()
        (specs / "behavior.md").write_text(
            "# Delta\n\n## ADDED Requirements\n\nNothing here.\n\n## Notes\n\n"
            "### Requirement: Misplaced\n#### Scenario: Result\nGiven x\nWhen y\nThen z\n",
            encoding="utf-8",
        )
        self.assertEqual(self.approve("specced", "product"), 1)

    def test_h1_terminates_delta_section(self):
        specs = self.root / "openspec/changes/change/specs"
        specs.mkdir()
        (specs / "behavior.md").write_text(
            "## ADDED Requirements\n\n# Different Document\n\n### Requirement: Misplaced\n"
            "#### Scenario: Result\nGiven x\nWhen y\nThen z\n",
            encoding="utf-8",
        )
        self.assertEqual(self.approve("specced", "product"), 1)

    def test_relative_executable_is_bound_from_project_root(self):
        executable = self.root / "check"
        executable.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        executable.chmod(0o755)
        identity = opsx.executable_identity(opsx.Context(self.root), ["./check"])
        self.assertEqual(identity["path"], str(executable.resolve()))
        self.assertEqual(identity["sha256"], opsx.file_digest(executable))

    def test_relative_path_entry_is_resolved_from_project_root(self):
        binary_dir = self.root / "bin"
        binary_dir.mkdir()
        executable = binary_dir / "check"
        executable.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
        executable.chmod(0o755)
        with mock.patch.dict(os.environ, {"PATH": "bin"}):
            identity = opsx.executable_identity(opsx.Context(self.root), ["check"])
        self.assertEqual(identity["path"], str(executable.resolve()))

    def test_check_timeout_is_bounded(self):
        policy_path = self.root / ".openspec/policy.json"
        policy = json.loads(policy_path.read_text(encoding="utf-8"))
        policy["checks"][0]["command"] = [sys.executable, "-c", "import time; time.sleep(5)"]
        policy["checks"][0]["required_for"] = ["specced", "verifying", "archived"]
        policy["checks"][0]["timeout_seconds"] = 1
        policy_path.write_text(json.dumps(policy), encoding="utf-8")
        self.assertEqual(opsx.main(["--root", str(self.root), "run-checks", "change", "--target", "specced"]), 1)
        receipt = json.loads((self.root / ".openspec/checks/change/specced/test.json").read_text(encoding="utf-8"))
        self.assertTrue(receipt["timed_out"])

    def test_descendant_holding_output_pipe_respects_deadline(self):
        policy_path = self.root / ".openspec/policy.json"
        policy = json.loads(policy_path.read_text(encoding="utf-8"))
        code = "import subprocess,sys; subprocess.Popen([sys.executable,'-c','import time; time.sleep(5)'])"
        policy["checks"][0]["command"] = [sys.executable, "-c", code]
        policy["checks"][0]["required_for"] = ["specced", "verifying", "archived"]
        policy["checks"][0]["timeout_seconds"] = 1
        policy_path.write_text(json.dumps(policy), encoding="utf-8")
        started = __import__("time").monotonic()
        self.assertEqual(opsx.main(["--root", str(self.root), "run-checks", "change", "--target", "specced"]), 1)
        self.assertLess(__import__("time").monotonic() - started, 3)

    @unittest.skipUnless(hasattr(os, "symlink"), "symlinks unavailable")
    def test_symlinked_control_directory_is_rejected(self):
        with tempfile.TemporaryDirectory() as raw_root, tempfile.TemporaryDirectory() as outside:
            root = Path(raw_root)
            (root / ".openspec").symlink_to(outside, target_is_directory=True)
            self.assertEqual(opsx.main(["--root", str(root), "init", "change", "--title", "Unsafe"]), 2)


if __name__ == "__main__":
    unittest.main()
