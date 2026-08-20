# Player Interaction Delta

## ADDED Requirements

### Requirement: Touch, pointer, and keyboard input place equivalent pieces

Every legal column choice must be available with a single touch pointer, a mouse pointer, and desktop keyboard controls.

#### Scenario: Pointer selects a legal column
Given a round is in progress
And a column is not full
When the player taps or clicks that column
Then the domain places the active player's piece in that column

#### Scenario: Keyboard selects a legal column
Given a round is in progress
And a column is not full
When the player activates that column with the keyboard
Then the domain state matches selection of the same column by pointer

#### Scenario: Full column provides rejection feedback
Given a round is in progress
And a column is full
When the player selects that column
Then no piece is placed
And the interface identifies that the column is unavailable

### Requirement: Interaction state remains unambiguous

The active player, selectable columns, occupied cells, round result, and winning line must remain distinguishable without relying on animation timing.

#### Scenario: Hover or focus previews a placement
Given a round is in progress
And a non-full column is hovered or keyboard-focused
When the interface renders the board
Then the lowest available cell in that column previews the active player's piece

#### Scenario: Winning line remains identified
Given a player has won the round
When the result is displayed
Then the winner is named
And the winning cells are visibly distinguished from other pieces

#### Scenario: Draw is announced
Given the round has ended in a draw
When the result is displayed
Then the interface announces the draw
And offers an action to start another round

### Requirement: Session controls are touch-safe

The player must be able to start a new round after completion and reset the current match without precision input.

#### Scenario: New round clears only round state
Given a round has ended
When the player activates New Round
Then an empty round starts with red active
And the match score remains visible and unchanged

#### Scenario: Match reset requires confirmation after progress
Given at least one piece has been played or a score has been recorded
When the player requests Reset Match
Then the game asks for confirmation before clearing the board and scores
