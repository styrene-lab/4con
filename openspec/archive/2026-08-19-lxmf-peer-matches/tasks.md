# LXMF Peer Matches Tasks

## 1. Protocol codec
<!-- specs: lxmf-integration -->
- [x] 1.1 Add failing tests for version 1 invitation, acceptance, turn, acknowledgement, and synchronization round trips
- [x] 1.2 Add failing tests for ordinary chat, malformed JSON, wrong application markers, and unsupported versions
- [x] 1.3 Implement the UTF-8 LXMF content envelope and typed decode errors

## 2. Identity-bound peer session
<!-- specs: peer-session -->
- [x] 2.1 Add failing reducer tests for invitation color assignment and acceptance source binding
- [x] 2.2 Implement invitation and acceptance transitions with stable game and message identifiers
- [x] 2.3 Add failing tests proving foreign and wrong-player identities cannot mutate a match
- [x] 2.4 Implement local and remote turn validation through the existing domain API

## 3. Idempotence and convergence
<!-- specs: peer-session -->
- [x] 3.1 Add failing tests for duplicate turns, duplicate acknowledgements, one buffered future turn, and excessive reordering
- [x] 3.2 Implement deterministic message deduplication, ply ordering, and bounded buffering
- [x] 3.3 Add failing tests for canonical state digest mismatch and atomic replay synchronization
- [x] 3.4 Implement canonical state hashing, sync requests, verified replay, and synchronization status
- [x] 3.5 Add and satisfy a complete alternating network-round convergence test

## 4. Operational styrene-rs delivery
<!-- specs: lxmf-integration -->
- [x] 4.1 Add the checked-out styrene-rs operational and two-node test dependencies
- [x] 4.2 Add a failing two-node test for serialized invitation content and inbound source attribution over LXMF
- [x] 4.3 Implement daemon message conversion and satisfy real Reticulum/LXMF delivery tests
- [x] 4.4 Add a complete round test exchanging encoded turns between two in-process styrene-rs nodes

## 5. Non-blocking Bevy bridge
<!-- specs: lxmf-integration -->
- [x] 5.1 Add failing tests for bounded outbound submission, inbound draining, and queue backpressure
- [x] 5.2 Implement the dedicated Tokio worker and bounded Bevy command/event channels
- [x] 5.3 Add an attachable network session resource and systems without changing local-play startup behavior
- [x] 5.4 Add host/join orchestration APIs plus local-turn, remote-turn, pending-acknowledgement, and synchronization feedback

## 6. Verification
<!-- specs: peer-session lxmf-integration -->
- [x] 6.1 Run the complete reducer, UI, and real two-node LXMF integration suite
- [x] 6.2 Verify formatting with `cargo fmt --package fourcon -- --check`
- [x] 6.3 Verify all targets and features with Clippy warnings denied
- [x] 6.4 Launch local mode and confirm the existing playable round remains available without network configuration
