# 4con Game Rules Delta

## ADDED Requirements

### Requirement: A new round creates the classic empty board

The game must create a seven-column by six-row board with every cell empty, red as the active player, and no result.

#### Scenario: New round has the standard initial state
Given a new round is created
When its state is inspected
Then all 42 cells are empty
And red is the active player
And the round is in progress

### Requirement: Legal pieces fall under gravity

The active player may place one piece in a non-full column, and the piece must occupy that column's lowest empty cell.

#### Scenario: Piece occupies the lowest empty cell
Given a column contains two pieces in its bottom cells
And the round is in progress
When the active player selects that column
Then their piece occupies the cell immediately above the existing pieces
And the occupied cells below it remain unchanged

#### Scenario: Legal placement alternates the active player
Given red is the active player
And at least one column accepts a piece without ending the round
When red places a piece in that column
Then yellow becomes the active player

#### Scenario: Full column rejects placement
Given all six cells in a column are occupied
And the round is in progress
When the active player selects that column
Then the board remains unchanged
And the active player remains unchanged

#### Scenario: Out-of-range column rejects placement
Given a round is in progress
When a placement targets a column outside the board
Then the board remains unchanged
And the active player remains unchanged

### Requirement: Four connected pieces win the round

After each legal placement, the game must detect four or more contiguous pieces belonging to that player horizontally, vertically, or diagonally and report the cells in one winning line.

#### Scenario: Horizontal connection wins
Given the active player has three contiguous pieces in one row
When they legally place a fourth contiguous piece in that row
Then the round is won by that player
And the winning cells identify four contiguous horizontal pieces

#### Scenario: Vertical connection wins
Given the active player has three contiguous pieces in one column
When they legally place a fourth contiguous piece in that column
Then the round is won by that player
And the winning cells identify four contiguous vertical pieces

#### Scenario: Rising diagonal connection wins
Given the active player has three pieces aligned on a rising diagonal
When they legally place the fourth contiguous diagonal piece
Then the round is won by that player
And the winning cells identify four contiguous diagonal pieces

#### Scenario: Falling diagonal connection wins
Given the active player has three pieces aligned on a falling diagonal
When they legally place the fourth contiguous diagonal piece
Then the round is won by that player
And the winning cells identify four contiguous diagonal pieces

### Requirement: A full board without a connection is a draw

The game must report a draw when the final empty cell is filled and that placement creates no winning line.

#### Scenario: Final non-winning placement draws
Given exactly one board cell is empty
And neither player has a winning line
When the active player legally fills that cell without creating a winning line
Then the round is a draw

### Requirement: Completed rounds reject further placements

No placement may alter a board after it has been won or drawn.

#### Scenario: Placement after completion changes nothing
Given a round has been won or drawn
When either player selects a column
Then the board remains unchanged
And the round result remains unchanged

### Requirement: Match scoring records round wins

The session must track red and yellow round wins, incrementing exactly once when a player wins and preserving both totals across new rounds.

#### Scenario: Winning a round increments the winner
Given neither player has scored in the match
When red completes a winning line
Then red's match score is one
And yellow's match score is zero

#### Scenario: New round preserves match score
Given one or more completed rounds have updated the match score
When the player starts a new round
Then the board returns to its initial state
And both match scores remain unchanged

#### Scenario: Match reset clears score and board
Given the match contains played pieces and recorded wins
When the player resets the match
Then both match scores are zero
And a new round is in its initial state
