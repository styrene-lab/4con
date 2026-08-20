# LXMF Peer-to-Peer Matches

## Intent

Add the first networked 4con vertical slice over the local `styrene-rs` Reticulum and LXMF implementation. Two peers must be able to discover or address one another, exchange a game invitation, bind their LXMF identities to red and yellow, and play a complete round without a centralized game service.

The implementation must preserve the existing deterministic game domain. Network input is an untrusted, delayed, duplicated, and potentially out-of-order command source; only a session reducer may translate a validated peer message into a domain move.

## Scope

### Included

- A versioned 4con protocol encoded in ordinary LXMF message content supported by `MobileNode::send_chat` and daemon message events.
- Invitations addressed to an LXMF delivery destination, acceptance bound to the inbound source identity, and deterministic color assignment.
- Alternating turn messages containing round, ply, column, and pre-move state digest.
- Application acknowledgements, duplicate suppression, bounded future-message buffering, and explicit state-sync requests on divergence.
- An asynchronous bridge that keeps Tokio and LXMF work off the Bevy render thread.
- An attachable Bevy peer-play resource for host/join orchestration plus connection-state, local-turn, remote-turn, delivery, and synchronization feedback.
- Integration tests using two mutually announced in-process `styrene-rs` nodes over a real loopback Reticulum interface.
- Pure reducer tests that deterministically inject duplicate, delayed, reordered, foreign-source, malformed, and divergent messages.

### Excluded

- A centralized game server, matchmaking service, account system, global lobby, spectator mode, chat, or rankings.
- More than two players, computer opponents, simultaneous games, or protocol compatibility beyond version 1.
- Propagation-node polling, offline push notifications, and long-term match persistence.
- QR scanning, host/join form controls, and final mobile packaging; the host application drives the peer-play API while invitations retain a QR-safe payload format.
- Repairing `styrene-rs` mobile identity custody, suspend/resume, shutdown, propagation verification, or interface configuration. Those upstream gaps require a separate `styrene-rs` change before production phone deployment.
- Trust claims beyond the source identity and delivery behavior exposed by the current `styrene-rs` inbound event boundary.

## Success Criteria

- Two in-process `styrene-rs` nodes exchange and accept a 4con invitation through LXMF without a game server.
- The inviting identity controls red, the accepting identity controls yellow, and messages from any other source cannot mutate the match.
- A legal local move is applied once, sent once per retry attempt, acknowledged by the peer, and produces the same board and digest on both peers.
- Duplicate delivery never places a second piece, and one buffered future turn is applied only after its missing predecessor arrives.
- A malformed, illegal, wrong-game, wrong-version, wrong-player, or wrong-state message leaves the domain unchanged and produces a typed protocol outcome.
- A complete alternating round transmitted over the two-node harness reaches the same win result and winning cells on both peers.
- Network work runs outside Bevy's update thread and is communicated through bounded channels.
- Existing local play remains available and all formatting, Clippy, unit, and integration checks pass.
