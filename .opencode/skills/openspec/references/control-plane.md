# OpenSpec Control Plane

## Security Model

The local control plane prevents accidental stage skipping and detects stale evidence. It does not authenticate repository writers. A writer can replace policy, state, or receipts and recompute unkeyed hashes.

For enforced workflows, execute OPSX in protected CI after external identity approval and pin policy with:

```text
OPSX_REQUIRE_POLICY_PIN=1
OPSX_POLICY_SHA256=<digest from policy-digest>
```

The protected CI configuration, not repository-local JSON, is the authority.

## Policy Version 2

```json
{
  "version": 2,
  "trust_mode": "local-advisory",
  "required_approvals": {
    "specced": ["product"],
    "planned": ["technical"],
    "testing": [],
    "implementing": [],
    "verifying": [],
    "archived": ["reviewer"]
  },
  "checks": [
    {
      "id": "test",
      "command": ["npm", "test"],
      "required_for": ["verifying", "archived"],
      "paths": ["package.json", "package-lock.json", "src/**", "tests/**"],
      "environment": ["CI", "NODE_ENV"],
      "timeout_seconds": 600,
      "max_output_bytes": 1048576
    }
  ]
}
```

Policy rules:

- Every transition target must have an approval array.
- Archive requires at least one role.
- At least one executable check must cover `verifying` and `archived`.
- Check objects reject unknown or missing fields.
- IDs and roles match `[a-z0-9][a-z0-9._-]*` and cannot repeat.
- Commands are direct argv arrays and never use a shell.
- Paths support only `*`, `?`, and `**` as a complete path segment; absolute paths, `..`, symlinks, and ambiguous bracket/brace syntax are rejected.
- `.git`, `.openspec`, Python bytecode, and `__pycache__` are excluded from source manifests.
- `PATH` is always environment-bound; listed variables are bound additionally.

## State And History

State version 2 records the current stage, registered tests, archive path, and a strict transition sequence. Every event binds:

- Sequence number and adjacent from/to stages.
- Non-empty actor label.
- Accepted gate digest.
- Previous event digest.
- Audit timestamp.

The chain detects malformed and accidental history edits. Because hashes are unkeyed, it does not prevent a repository writer from constructing a new chain.

## Gate Digest

Canonical JSON is encoded with sorted keys and compact separators. A gate digest binds:

```json
{
  "change": "auth-refresh",
  "target": "archived",
  "artifacts": {"openspec/changes/auth-refresh/proposal.md": "<sha256>"},
  "policy": "<sha256>",
  "state": {
    "stage": "verifying",
    "history_tip": "<event-sha256>",
    "registered_tests": ["tests/test_auth.py"]
  },
  "checks": {"test": "<validated-receipt-sha256>"}
}
```

Approval receipts are excluded to avoid a circular digest. The policy already binds required roles.

## Local Attestations

An approval receipt contains version, change, target, role, actor label, gate digest, note, and timestamp. `approve` requires the target to be the next stage and all non-approval prerequisites to pass first.

This receipt is a content-bound local attestation, not authenticated identity evidence. External CI approvals or signatures are required for authoritative review.

## Check Receipts

A valid receipt binds:

- Exact command array.
- Exact transition target and current lifecycle history tip.
- Sorted source manifest and digest.
- Resolved executable path and content hash.
- Digest of `PATH` plus configured environment variables.
- Exit code, timeout result, and source-mutation result.
- Output byte counts and SHA-256 hashes.
- Audit timestamps.

Output is hashed incrementally and only the configured prefix is displayed. A timeout kills the command process group. Gates strictly validate receipt types and all required fields.

Checks still run in a mutable working directory. Pre/post hashing detects persistent mutations, not a hostile command that restores original bytes before exit. Protected workflows should run against an immutable checkout or sandbox.

## Filesystem Safety

- Authority paths are project-contained and reject symlink components.
- JSON uses unique securely-created temporary files, fsync, and atomic replacement.
- Mutations hold a POSIX advisory lock.
- Source enumeration does not follow symlink directories or files.
- Archive journals `prepared`, `moved`, and `committed` phases, syncs rename parents, writes archived state, then removes the journal and best-effort syncs its directory.
- `recover` rolls back a move whose state remained `verifying`, or completes cleanup when archived state was already persisted.

The lock coordinates OPSX processes only. Arbitrary external filesystem writers are outside the local trust boundary.
