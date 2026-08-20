---
name: openspec
description: OpenSpec and OPSX spec-driven change lifecycle with deterministic gates, local attestations, executable checks, and archive transactions. Use when proposing, specifying, planning, implementing, verifying, approving, or archiving a non-trivial change under openspec/ or ai/openspec/.
compatibility: Requires Python 3.9 or newer on POSIX and project-specific check tools.
metadata:
  lifecycle: proposed-specced-planned-testing-implementing-verifying-archived
  enforcement: deterministic-local-control-plane
---

# OpenSpec

Use OpenSpec for multi-file work, public API or data-model changes, cross-cutting behavior, and changes requiring review. Skip it for mechanical edits whose correctness is obvious.

```text
proposed -> specced -> planned -> testing -> implementing -> verifying -> archived
```

Markdown owns intent and acceptance criteria. `scripts/opsx.py` owns normal local transitions and validates structured evidence before advancing.

## Trust Boundary

The repository-local control plane is deterministic and tamper-evident against accidental edits, not tamper-proof against a process that can rewrite the repository. Local actor names and receipts are self-attested. Hashes provide content binding and freshness; they do not authenticate a person.

Use protected CI for authoritative enforcement:

1. Put the transition job behind the CI provider's authenticated environment approval.
2. Protect the workflow and expected policy digest outside contributor-controlled files.
3. Set `OPSX_REQUIRE_POLICY_PIN=1` and `OPSX_POLICY_SHA256=<trusted digest>` in protected CI variables.
4. Run required checks and the transition inside that controlled environment on an immutable checkout.
5. Use signed commits or external attestations when non-repudiation is required.

Do not represent a local `approve` receipt as a cryptographic signature or proof of identity.

## Invoke

Resolve this skill's directory from the loaded skill metadata:

```bash
python3 <skill-dir>/scripts/opsx.py --root <project-root> <command>
```

Do not copy the script into a target repository. Run the implementation shipped with this skill.

## Initialize

```bash
python3 <skill-dir>/scripts/opsx.py --root . init auth-refresh --title "Refresh token rotation"
```

This creates:

```text
openspec/changes/auth-refresh/proposal.md
.openspec/policy.json
.openspec/state/auth-refresh.json
```

Edit `.openspec/policy.json` before advancing. Replace the placeholder check with the project's real command. Version 2 policy requires at least one check for `verifying`, one for `archived`, and at least one archive attestation role.

After policy review, obtain the digest for protected CI:

```bash
python3 <skill-dir>/scripts/opsx.py --root . policy-digest
```

## Artifacts

```text
openspec/changes/<change>/
  proposal.md
  specs/<domain>.md
  design.md
  tasks.md
```

Specs are delta specs with `ADDED`, `MODIFIED`, or `REMOVED Requirements`. Every requirement needs at least one scenario, and every scenario needs Given, When, and Then steps. The validator ignores HTML comments and fenced code examples.

Group tasks by scenario or spec domain:

```markdown
## 1. Token rotation
<!-- specs: auth/tokens -->
- [ ] 1.1 Add a failing reuse test
- [ ] 1.2 Rotate the token family atomically
- [ ] 1.3 Assert reuse revokes the family
```

Malformed checkbox lines are gate failures rather than ignored work.

## Control Plane

```text
.openspec/
  policy.json
  state/<change>.json
  approvals/<change>/<target>/*.json
  checks/<change>/<target>/<check-id>.json
  archive-journal/<change>.json
```

The implementation provides:

- Canonical SHA-256 manifests over sorted project-relative paths and file contents.
- Portable `*`, `?`, and whole-segment `**` source patterns with traversal and symlink rejection.
- Strict policy, state, transition-history, approval, and check-receipt schemas.
- A hash-chained transition history and next-stage-only gates.
- Local attestations bound to artifacts, current lifecycle state, policy, and validated check receipt hashes.
- Target-specific checks bound to the current lifecycle history, source manifests, the exact resolved executable content, `PATH`, and configured environment values.
- Check timeouts, process-group termination, incremental output hashing, and bounded terminal output.
- A process lock, secure unique temporary files, fsync, and atomic file replacement.
- Archive movement and state update under one journaled operation, with `recover` for interrupted moves.

Checks run against the working directory, not an immutable filesystem snapshot. A hostile check can modify and restore inputs before exit. Use an immutable CI checkout or sandbox when checks are an enforcement boundary.

## Workflow

`transition` always evaluates the gate itself. A separate `gate` call is useful for diagnostics but does not reserve or authorize a later transition.

```bash
# Write proposal and specs, then record the required local product attestation.
python3 <skill-dir>/scripts/opsx.py --root . approve auth-refresh --target specced --role product --actor alice
python3 <skill-dir>/scripts/opsx.py --root . transition auth-refresh --to specced --actor alice

# Add design.md and tasks.md.
python3 <skill-dir>/scripts/opsx.py --root . approve auth-refresh --target planned --role technical --actor bob
python3 <skill-dir>/scripts/opsx.py --root . transition auth-refresh --to planned --actor bob

# Create failing test stubs and register paths before entering testing.
python3 <skill-dir>/scripts/opsx.py --root . register-test auth-refresh tests/test_auth.py
python3 <skill-dir>/scripts/opsx.py --root . transition auth-refresh --to testing --actor bob

# Preserve failing-run evidence externally, then implement.
python3 <skill-dir>/scripts/opsx.py --root . transition auth-refresh --to implementing --actor bob

# Complete tasks and generate fresh check receipts.
python3 <skill-dir>/scripts/opsx.py --root . run-checks auth-refresh --target verifying
python3 <skill-dir>/scripts/opsx.py --root . transition auth-refresh --to verifying --actor bob

# Rerun archive-required checks before final attestation.
python3 <skill-dir>/scripts/opsx.py --root . run-checks auth-refresh --target archived
python3 <skill-dir>/scripts/opsx.py --root . approve auth-refresh --target archived --role reviewer --actor carol
python3 <skill-dir>/scripts/opsx.py --root . transition auth-refresh --to archived --actor carol
```

`approve` refuses to create an attestation until all non-approval prerequisites for that exact next transition pass. Any later change to bound artifacts, state, policy, environment, executable, or checks invalidates it.

## Stage Gates

| Target | Requirements |
| --- | --- |
| `specced` | Meaningful proposal, valid delta specs, configured local attestations |
| `planned` | Meaningful design, strict task list, configured local attestations |
| `testing` | Planned artifacts and registered test files that exist |
| `implementing` | Testing evidence remains valid |
| `verifying` | All tasks complete and fresh required check receipts |
| `archived` | Fresh archive checks, final attestations, and successful journaled content move |

## Operating Rules

1. Read `status` before changing an existing change.
2. Keep specs and tasks synchronized with implementation discoveries.
3. Register test files before implementation. Registration proves path existence, not a failing TDD baseline.
4. Generate required receipts with `run-checks`; do not manually author them.
5. Never impersonate an approver. In authoritative workflows, rely on external identity controls.
6. Treat stale evidence as a required rerun or renewed attestation.
7. If an archive operation reports an interrupted journal, run `recover <change>` and inspect ambiguous states manually.
8. Never weaken policy merely to make a gate pass.

## Commands

```text
init CHANGE --title TITLE
status [CHANGE] [--json]
register-test CHANGE PATH
approve CHANGE --target STAGE --role ROLE --actor ACTOR [--note NOTE]
run-checks CHANGE --target STAGE [--check ID]
gate CHANGE --target STAGE [--json]
transition CHANGE --to STAGE --actor ACTOR
recover CHANGE
policy-digest
```

Exit code `0` means success, `1` means a denied gate or failed check, and `2` means invalid input or corrupt control data.

See `references/control-plane.md` for schemas and security properties.
