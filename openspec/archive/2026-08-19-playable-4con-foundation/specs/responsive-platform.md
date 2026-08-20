# Responsive Platform Delta

## ADDED Requirements

### Requirement: The game is portrait-first and continuously responsive

The playfield must adapt from narrow portrait phones through landscape and desktop windows without recreating the game domain.

#### Scenario: Minimum portrait viewport remains playable
Given the application has a 360 by 640 logical-pixel content area
And platform safe-area insets are applied
When a round is displayed
Then all 42 board cells, turn state, score, and session controls are reachable
And no required control is clipped by the safe area

#### Scenario: Runtime resize preserves the match
Given a round is in progress or complete
When the viewport changes between portrait, landscape, or desktop proportions
Then the board is laid out for the new dimensions
And pieces, active player, result, winning cells, and match scores remain unchanged

### Requirement: Platform input differences do not alter game rules

The same domain command and legality checks must handle touch, mouse, and keyboard interactions on every applicable target.

#### Scenario: Equivalent input produces equivalent domain state
Given identical rounds are running with different input configurations
When the same legal column is selected by each input method
Then the resulting domain states are identical

#### Scenario: Multiple touches commit at most one placement
Given one touch is selecting a column
When another touch begins concurrently
Then at most one piece is placed
And the game remains in a valid state

### Requirement: The initial application is self-contained

The playable game must boot and run without accounts, network connectivity, or downloaded runtime assets.

#### Scenario: Offline launch reaches a playable round
Given a supported build is launched without network access
When startup completes
Then the player reaches a playable 4con round
And no core rule or interaction depends on a remote service

#### Scenario: Missing optional presentation asset does not corrupt rules
Given an optional presentation asset cannot be loaded
When the game continues or reports the presentation error
Then the domain state remains valid
And no illegal placement is introduced
