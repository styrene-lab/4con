# Dialable Computer Opponent Design

## Pure engine

`ai.rs` owns no Bevy or network types. It consumes `&Round`, a bounded `Difficulty`, and a variation seed, and returns an optional legal column. Search works on cloned rounds through the same `place` method as human play, so it cannot invent illegal board states.

Move generation is center-first. Levels 2 and above take immediate wins; levels 3 and above block one-ply losses. Remaining candidates are scored by alpha-beta minimax from the selecting player's perspective with a transposition table keyed by compact board state, side to move, and remaining depth. Evaluation scores every horizontal, vertical, and diagonal four-cell window, with stronger weights for playable threats and center control.

Depth increases monotonically: levels 0 and 1 do not search, levels 2 and 3 are tactical, levels 4 through 9 search progressively from two through eight plies, and level 10 uses iterative deepening through at least ten plies under a fixed think budget. If the budget expires, the last fully completed depth wins. Equal and near-equal lower-level moves use a deterministic board-and-seed selector, making tests reproducible while allowing play variety.

## Application integration

`ComputerOpponent` is a Bevy resource containing enabled state, bounded difficulty, variation counter, and a one-shot think timer. Local mode remains Human Red versus Human Yellow until enabled. Three compact controls occupy a second action row: decrease, toggle, and increase. The existing network status text displays `COMPUTER LEVEL N` when enabled.

Human column and keyboard input is gated when enabled Yellow is active. After Red places, the AI system starts a short timer, selects one move when it expires, places it through `Match::place`, increments the variation seed, and clears the timer. Peer sessions disable the AI system without changing the user's saved local setting.

## Performance and claims

Level 10 is intended to be extremely strong, not represented as a formal perfect solver. Search is bounded to prevent frame stalls on mobile-class hardware. Unit tests assert tactical behavior and legal immutability; they avoid wall-clock assertions that would be flaky across CI machines.
