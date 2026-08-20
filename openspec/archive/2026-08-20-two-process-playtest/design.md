# Two Process Playtest Harness Design

## Peer process

`fourcon-playtest-peer` is a headless binary with `host` and `join` modes. It owns one `DirectMobileNode`, one `StyreneBridge`, and one `PeerSession`. The host prints a prefixed ticket line before waiting for an invitation. The joiner consumes that ticket and initiates the existing session. The host accepts automatically.

Each peer runs the same reducer loop. When its local player is active and no local move is awaiting acknowledgement, it selects the column for the current ply from `0,0,1,1,2,2,3`. All `SessionEffect::Send` values go through `StyreneBridge`; inbound envelopes return through the bridge and are reduced normally. Progress records expose role, ply, and event without making test decisions outside the production reducer.

The joiner is Red and only succeeds after `TurnAcknowledged` for ply six. The host is Yellow and only succeeds after the acknowledgement generated for ply six has produced a `BridgeEvent::Sent`. Both emit one final `PLAYTEST_RESULT` JSON record containing role, winner, move count, and state digest.

## Coordinator

`scripts/e2e-playtest.sh` builds the peer binary, creates a temporary run directory, starts the host, extracts only the prefixed ticket line, and starts the joiner. A watchdog bounds the process group. The script waits for both exit statuses, parses their prefixed JSON results, and compares winner, move count, and digest. Temporary logs are deleted on success and retained on failure.

## Verification

A lightweight process test invokes the coordinator as a subprocess and asserts successful convergence. Existing all-target tests and Clippy compile the peer binary and protect shared protocol behavior.
