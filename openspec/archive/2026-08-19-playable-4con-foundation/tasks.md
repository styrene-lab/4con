# Playable 4con Foundation Tasks

## 1. Core round rules
<!-- specs: game-rules -->
- [x] 1.1 Create the Rust package and pure domain types for players, coordinates, board cells, and initial round state
- [x] 1.2 Add failing domain tests for gravity, turn alternation, full columns, and out-of-range columns
- [x] 1.3 Implement atomic placement and typed rejection outcomes
- [x] 1.4 Add failing tests for horizontal, vertical, rising-diagonal, and falling-diagonal wins
- [x] 1.5 Implement deterministic winning-line detection through the latest piece
- [x] 1.6 Add and satisfy draw and post-completion rejection tests

## 2. Match lifecycle
<!-- specs: game-rules interaction -->
- [x] 2.1 Add failing tests for one-time score increments, score-preserving new rounds, and full match reset
- [x] 2.2 Implement match scoring, new-round behavior, and match reset
- [x] 2.3 Implement progress-aware reset confirmation state without allowing background board input

## 3. Unified player interaction
<!-- specs: interaction responsive-platform -->
- [x] 3.1 Create the Bevy application shell and render the board, pieces, turn, score, and result from the domain resource
- [x] 3.2 Route touch and mouse column hit targets through one domain command path
- [x] 3.3 Add keyboard column shortcuts and focus navigation through the same command path
- [x] 3.4 Limit concurrent input to one placement per update and test equivalent command outcomes
- [x] 3.5 Add legal-column hover or focus previews, full-column rejection feedback, and persistent winning-cell treatment
- [x] 3.6 Add touch-safe New Round, Reset Match, and reset-confirmation controls

## 4. Responsive and offline platform behavior
<!-- specs: responsive-platform -->
- [x] 4.1 Implement safe-area-aware portrait layout for a 360 by 640 logical-pixel content area
- [x] 4.2 Add landscape and desktop layout modes that resize without replacing the domain resource
- [x] 4.3 Test layout calculations and state preservation across runtime viewport changes
- [x] 4.4 Keep core visuals procedural and handle optional presentation asset failure without domain mutation

## 5. Verification
<!-- specs: game-rules interaction responsive-platform -->
- [x] 5.1 Run the complete host test suite and close domain and interaction coverage gaps
- [x] 5.2 Verify formatting with `cargo fmt --all -- --check`
- [x] 5.3 Verify all targets and features with Clippy warnings denied
- [x] 5.4 Verify the host application launches into an offline playable round
