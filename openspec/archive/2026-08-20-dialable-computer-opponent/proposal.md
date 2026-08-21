# Dialable Computer Opponent

## Intent

Add a local computer opponent with a visible difficulty dial from 0 through 10. Level 0 should be approachable and varied; level 10 should be tactically reliable and effectively prohibitive for casual and strong human play, while remaining responsive on the supported Mac and future mobile targets.

Because Connect Four is a solved first-player win, a Yellow computer cannot be mathematically unbeatable against a perfect Red opening. The product label therefore describes practical strength rather than claiming an impossible game-theoretic guarantee.

## Scope

- A pure, independently tested move-selection engine over the existing `Round` domain.
- Immediate win and threat detection, center-aware evaluation, alpha-beta pruning, and transposition caching.
- Difficulty-dependent search depth and controlled move variation.
- Human Red versus computer Yellow in local mode, with visible enable and `0..10` controls.
- A short think delay and input gating while it is the computer's turn.

This excludes network bots, computer-versus-computer UI, opening-book downloads, cloud inference, persistent player ratings, and claims of formal perfect play.

## Success Criteria

- Every difficulty returns a legal move without mutating the supplied round.
- Level 0 varies among legal moves and can make deliberate mistakes.
- Tactical levels take immediate wins and upper levels block immediate losses.
- Level 10 chooses the center on an empty board, resolves forced tactics covered by tests, and searches at least ten plies when budget permits.
- The local UI can enable or disable the computer and adjust difficulty from 0 through 10.
- Human input is ignored during the computer's turn, while local two-player and network play retain existing behavior.
