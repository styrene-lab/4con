# Playable 4con Foundation

## Intent

Deliver the first complete vertical slice of 4con as a Bevy-based Rust application. Two players sharing one device must be able to play a complete classic Connect Four match, see whose turn it is, recognize a win or draw, and immediately start another round.

The implementation must establish a deterministic game domain independent of rendering and input devices so the same rules power mobile and desktop builds and can be tested without launching Bevy.

## Scope

### Included

- Classic Connect Four on a seven-column by six-row board.
- Two local players alternating red and yellow pieces, with red moving first.
- Gravity-based placement, full-column rejection, wins in all four line directions, and draw detection.
- Touch-first column selection with equivalent mouse behavior and keyboard support on desktop.
- Responsive portrait and landscape layouts with clear turn, result, and legal-column feedback.
- New-round and match-reset flows with session win totals.
- Bevy application structure and build configuration suitable for Android, iOS, macOS, Windows, and Linux.
- Automated domain tests and host-platform application checks.

### Excluded

- Computer opponents, online multiplayer, matchmaking, accounts, chat, and spectators.
- Alternate board sizes, connect lengths, opening rules, handicaps, timers, and undo.
- Saved matches, cloud synchronization, analytics, monetization, and leaderboards.
- WebAssembly delivery and app-store release automation.
- Final animation polish, audio, localization, and accessibility certification.

### Product Assumptions

- A match is a local sequence of rounds; each win increments that player's displayed total and draws do not.
- Red starts every round for the initial ruleset.
- Selecting any non-full column drops a piece into its lowest empty cell.
- Input is ignored after a round ends until the player starts a new round or resets the match.
- Procedural visuals are acceptable when board cells, piece colors, turn, legal columns, and the winning line remain unambiguous.

## Success Criteria

- The domain always places pieces in the lowest open row and never mutates state for a full or out-of-range column.
- Players alternate after every legal move, while rejected moves preserve the active player.
- Horizontal, vertical, and both diagonal runs of four enter the correct won state and identify the winning cells.
- Filling the board without a winning line enters a draw state.
- Every round action is available through touch and mouse, with keyboard parity on desktop.
- The complete game remains usable at a 360 by 640 logical-pixel viewport with safe-area insets.
- Runtime resizing preserves the board, active player, round result, and match score.
- Domain tests cover placement, turn order, invalid moves, every win direction, draw detection, and post-game input rejection.
- Formatting, Clippy, and all tests pass through the OpenSpec check policy.
