# Computer Opponent Delta

## ADDED Requirements

### Requirement: Difficulty is bounded and behaviorally meaningful

The computer opponent shall expose integer levels from 0 through 10. Increasing levels shall not reduce configured search depth or tactical safeguards, while level 0 shall retain legal move variety.

#### Scenario: Difficulty clamps at both ends

Given a caller constructs difficulty below 0 or above 10 through adjustment
When the difficulty is updated
Then the effective value remains within 0 through 10

#### Scenario: Beginner moves vary

Given the same non-terminal round with multiple legal columns
When level 0 selects moves with different variation seeds
Then every selected column is legal
And more than one legal column can be selected

### Requirement: Computer search is legal and tactical

The engine shall inspect the existing immutable round, return a legal column, and use immediate tactics before bounded alpha-beta search at applicable levels.

#### Scenario: Winning move is available

Given the computer has a legal move that wins immediately
When difficulty 2 or higher selects a move
Then it selects an immediate winning column

#### Scenario: Opponent threatens an immediate win

Given the opponent has exactly one immediate winning column
When difficulty 3 or higher selects a move
Then it blocks that column unless the computer can win immediately

#### Scenario: Strong search starts centrally

Given an empty round and level 10
When the computer selects its move as Red
Then it selects the center column

### Requirement: Local computer mode is explicit and responsive

The UI shall keep local two-player as the default, allow computer mode to be toggled, expose bounded difficulty controls, and automatically place Yellow moves after a short visible delay.

#### Scenario: Human enables computer play

Given a local game with computer mode disabled
When the player activates the computer control
Then Yellow becomes computer-controlled
And the network status area displays the selected level

#### Scenario: Computer owns the active turn

Given computer mode is enabled and Yellow is active
When the human taps a column or presses a move key
Then no human Yellow placement occurs
And the computer places exactly one legal Yellow piece after its think delay

#### Scenario: Network match is active

Given a peer session is attached
When computer controls are activated or a network turn is processed
Then no computer move is generated
And peer-session turn ownership remains authoritative
