# LXMF Peer Matches Design

## Operational Boundary

The game integrates with the checked-out `styrene-rs` workspace through its operational daemon interfaces, not the schema-only `styrene-lxmf::sdk` module. Production code consumes `styrene_ipc::traits::Daemon`: `send_chat` addresses an LXMF delivery destination and `subscribe_messages` yields inbound `DaemonEvent::Message` values attributed to a source identity. The two-node integration test uses `styrene-e2e::two_connected_nodes`, which starts complete mutually announced nodes and exercises LXMF signing, Reticulum path discovery, links, wire delivery, inbound workers, and persistence.

The game depends on sibling `styrene-rs` crates by path for this development slice. Pinning a published or Git revision is deferred until the upstream mobile runtime is ready to consume independently.

## Protocol Encoding

Protocol messages are compact JSON because the current common `MobileNode::send_chat` boundary accepts UTF-8 content rather than arbitrary bytes or fields. Every envelope contains an exact application marker, protocol version, game identifier, message identifier, and a tagged body. Ordinary LXMF chat therefore remains distinguishable and ignored by the game bridge.

Version 1 bodies are:

- `invite`: inviter delivery destination and invitation nonce.
- `accept`: accepter delivery destination and invitation nonce.
- `turn`: round number, zero-based ply, column, and canonical pre-move digest.
- `ack`: round number, ply, and canonical post-move digest.
- `sync_request`: round, next expected ply, and local digest.
- `sync_state`: round, ordered columns, and resulting digest.

Message identifiers are random at creation and stable across retries. A game identifier is created with the invitation and remains fixed for the session. Identifiers are represented as lowercase hexadecimal so invitation content remains QR-safe without another binary encoding layer.

## Session Reducer

`PeerSession` is pure synchronous Rust. It owns the player identity and delivery-destination bindings, the deterministic `Match`, ordered columns for the current round, expected ply, acknowledged message identifiers, at most one buffered future turn, and a connection status. It accepts explicit local intents or decoded inbound values and returns typed effects; it never sends network traffic itself.

Effects include an outbound envelope, apply acknowledgement, synchronization request, status update, and protocol rejection. This permits exhaustive tests without Bevy, Tokio, sockets, timing, or Reticulum.

The inviter is always red and may issue ply zero only after receiving acceptance. The accepting inbound source becomes yellow. Once established, every inbound game command is checked against the stored source identity before any game mutation.

Local turns are applied optimistically through `Match::place`, recorded in the round log, and emitted with the digest captured before placement. The domain's active player then prevents another local move. Remote turns validate source, game, version, round, ply, pre-move digest, and column before using the same domain operation. Duplicate turns are recognized by round and ply and reproduce an acknowledgement without mutation.

## Canonical Digest And Synchronization

The state digest is SHA-256 over an explicit canonical byte sequence: protocol-state version, scores, round result, active player, placed count, and all 42 cells in column/row order. It does not hash Rust memory layouts, debug output, JSON, or Bevy state.

A digest mismatch emits `sync_request` and freezes network moves. The peer responds with the ordered column log for the current round. The receiver rebuilds a fresh domain round by replaying those columns, verifies the claimed digest, and atomically replaces network session state only if every move is legal and the final digest matches. Invalid snapshots do not partially mutate state.

## Async Styrene Bridge

One dedicated thread owns a current-thread Tokio runtime and an `Arc<dyn Daemon>`. It subscribes to daemon message events and accepts commands through a bounded standard channel. Outbound protocol content calls `DaemonMessaging::send_chat`; inbound messages are decoded and forwarded with their source identity through another bounded channel.

Bevy systems only call non-blocking `try_send` and `try_recv`. Queue saturation becomes explicit UI feedback. Runtime path resolution, link establishment, retries, and shutdown never run in a Bevy system.

For deterministic tests, bridge-facing code also accepts already-decoded `InboundMessage` values. This seam tests reducer behavior; the two-node test separately proves that the exact serialized content and source attribution survive real styrene-rs delivery.

## Bevy Integration

Local mode remains the startup default. An attachable `PeerPlay` resource lets a native or desktop host provide its daemon, local identity and delivery address, initiate an invitation, or accept a pending invitation. Form controls and QR scanning remain host concerns in this slice. Network status augments the existing turn/result text. Board interaction is accepted only when the session is active, synchronized, has no local turn pending acknowledgement, and the bound local identity controls the domain's active player.

The current board remains visible during delivery delay or synchronization. Network state changes do not recreate the Bevy UI or maintain a second board model.

## Upstream Mobile Constraints

The current `styrened::mobile::MobileNode` does not set its delivery hash, start inbound/announce/link workers, or expose direct mobile interface configuration. This change does not hide those gaps behind a fake phone-ready facade. It proves the game protocol against the complete operational node composition and builds the non-blocking daemon bridge. A subsequent `styrene-rs` OpenSpec change must harden `MobileNode` and mobile interfaces before native phone packaging can instantiate this bridge directly.

## Verification

Reducer tests cover every rejection and recovery path with no sleeps. Codec tests cover markers, versions, malformed input, and stable retries. Bridge queue tests cover backpressure. Serialized integration tests create two real nodes, send invitation and turn content through LXMF, and check source attribution and bidirectional delivery. The repository policy requires package formatting, Clippy with warnings denied, and all-target/all-feature tests.
