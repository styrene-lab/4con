# Peer Session Delta

## ADDED Requirements

### Requirement: An invitation establishes one identity-bound game

An inviting peer must create a unique game identifier, advertise its LXMF delivery destination, and assign itself red. Acceptance must bind the accepting inbound source identity to yellow and its advertised delivery destination to replies.

#### Scenario: Invitation is accepted by a remote identity
Given red has created an invitation for a new game
And yellow receives that invitation from red's LXMF source identity
When yellow accepts and red receives the acceptance
Then both sessions use the same game identifier
And both sessions bind red and yellow to the same source identities
And the round begins with red as the only peer allowed to move

#### Scenario: Acceptance from a different source is rejected
Given red sent an invitation that was accepted by one yellow identity
When an acceptance or game command arrives from another source identity
Then the established player bindings remain unchanged
And the match state remains unchanged

### Requirement: Only the bound active peer may place a piece

Every network turn must identify its round, ply, selected column, and expected pre-move state digest. A session may apply it only when the inbound source controls the active player and all sequencing and state fields match.

#### Scenario: Valid remote turn advances both peers
Given both peers have identical active sessions
And the remote identity controls the active player
When a legal turn with the expected round, ply, and state digest arrives
Then the session applies that column through the game domain
And both peers produce the same post-move digest
And the receiver emits an application acknowledgement

#### Scenario: Wrong player cannot move
Given both player identities are bound
And it is red's turn
When a turn arrives from yellow's source identity
Then the board and active player remain unchanged
And the session reports a wrong-player outcome

#### Scenario: Divergent state requests synchronization
Given a turn identifies the expected round and ply
But its pre-move digest differs from the receiver's digest
When the receiver validates the turn
Then the board remains unchanged
And the receiver emits a state synchronization request

### Requirement: Delivery anomalies do not duplicate game actions

The session must be idempotent for repeated protocol messages and tolerate bounded reordering without violating turn order.

#### Scenario: Duplicate turn is idempotent
Given a turn has already been applied and acknowledged
When the same protocol message is delivered again
Then no additional piece is placed
And the receiver emits the same acknowledgement outcome

#### Scenario: One future turn waits for its predecessor
Given the session expects ply four
When a validly formed turn for ply five arrives before ply four
Then ply five is retained without changing the board
When the valid turn for ply four subsequently arrives
Then ply four is applied first
And buffered ply five is applied only if it is now legal

#### Scenario: Excessively future turn is rejected
Given the session expects a particular ply
When a turn arrives more than one ply ahead
Then the message is not buffered
And the match state remains unchanged

### Requirement: A complete network round converges

All legal turn outcomes, including a win or draw, must be derived independently by both peers from the same ordered commands.

#### Scenario: Network moves complete a winning round
Given red and yellow have accepted a peer session
When they exchange an alternating sequence that creates a winning line
Then both peers report the same winner
And both peers report the same winning coordinates
And neither peer accepts another turn for that round
