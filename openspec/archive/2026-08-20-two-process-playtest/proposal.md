# Two Process Playtest Harness

## Intent

Provide a repeatable end-to-end playtest that launches two independent 4con processes, connects them through the production direct TCP/LXMF path, completes invitation and acceptance, plays a deterministic winning round, and verifies that both peers converge.

## Scope

- A headless peer executable with host and join roles.
- Independent identity and data directories for each process.
- Existing connection tickets, `DirectMobileNode`, `StyreneBridge`, protocol envelopes, and `PeerSession` reducer.
- A coordinator script that transfers the host ticket, enforces a timeout, captures logs, and validates both final results.
- Machine-readable progress and result lines suitable for local use and CI.

This excludes GUI automation, randomized gameplay, fault injection, WAN traversal, and performance benchmarking.

## Success Criteria

- The coordinator launches two OS processes rather than two nodes in one process.
- The joiner invites, the host accepts, and seven alternating moves travel over real LXMF.
- Red wins with columns `0,0,1,1,2,2,3` and receives the final acknowledgement.
- Both processes report the same final state digest, winner, and move count.
- Timeout, child failure, malformed output, or divergent results make the harness exit nonzero with retained logs.
