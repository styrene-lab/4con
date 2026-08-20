# LXMF Integration Delta

## ADDED Requirements

### Requirement: Game envelopes use the operational LXMF content path

Protocol version 1 messages must serialize to UTF-8 content accepted by `styrened` send-chat APIs and recover all game fields from inbound daemon message events.

#### Scenario: Game envelope survives LXMF delivery
Given two mutually announced in-process styrene-rs nodes
And one node serializes a valid game envelope
When it sends that content to the other node's LXMF delivery destination
Then the receiving node records the same protocol fields
And the inbound record identifies the sending source identity

#### Scenario: Non-game LXMF content is ignored
Given an inbound LXMF message contains ordinary chat or another application protocol
When the game bridge inspects the content
Then it does not pass a command to the game session
And existing LXMF message handling remains available

#### Scenario: Unsupported protocol version is rejected
Given LXMF content identifies 4con with an unsupported protocol version
When the bridge decodes it
Then it reports an unsupported-version outcome
And no session or domain state is changed

### Requirement: LXMF processing does not block Bevy updates

The operational LXMF node and its Tokio tasks must run outside the Bevy update thread, communicating with game systems through bounded command and event queues.

#### Scenario: Bevy queues an outbound turn
Given a connected peer session and a legal local move
When the Bevy system submits its encoded envelope
Then submission returns without waiting for Reticulum path resolution or delivery
And the network worker processes the outbound command asynchronously

#### Scenario: Queue capacity is exhausted
Given the bounded outbound queue is full
When another game message is submitted
Then the UI receives explicit backpressure feedback
And the message is not silently discarded

### Requirement: Network status is visible to both players

The interface must distinguish invitation, waiting, local-turn, remote-turn, pending acknowledgement, delivery failure, synchronization, and terminal round states without replacing the domain match.

#### Scenario: Local move waits for acknowledgement
Given it is the local player's turn in a connected session
When the local player places a legal piece
Then the interface marks that turn as pending delivery acknowledgement
And prevents another local placement while the peer is expected to move

#### Scenario: Synchronization preserves visible match context
Given a peer detects divergent state
When synchronization begins
Then the current board remains visible
And the interface identifies that network moves are temporarily unavailable
