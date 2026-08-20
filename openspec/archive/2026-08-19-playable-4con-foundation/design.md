# Playable 4con Foundation Design

## Architecture

The application is one Rust package with a library and binary. The library exposes a pure game domain plus the Bevy application plugin; the binary only constructs and runs the app. Domain code must not depend on Bevy ECS, rendering, windowing, or input resources.

The implementation is split into these responsibilities:

- `domain`: board coordinates, players, round status, legal placement, win detection, round lifecycle, and match scoring.
- `app`: Bevy states, systems, and events that translate user intent into domain commands and synchronize presentation entities from domain state.
- `layout`: viewport-dependent measurements used to render the same match in portrait, landscape, and desktop windows.

## Domain Model

`Match` owns the red and yellow scores and the current `Round`. `Round` owns a fixed 7 by 6 board, active player, result, and winning cells. Rows are indexed from bottom to top so gravity selects the first empty row in a column without presentation-specific conversion.

Placement is an atomic domain operation returning a typed outcome. It validates the round state and column before mutation, places one piece, computes a win or draw, and only then changes the active player when play continues. Match score updates happen on the transition from in-progress to won, preventing duplicate increments.

Winning-line detection examines the four axes through the newly placed piece. It walks in both directions on each axis, combines contiguous coordinates, and records a deterministic group of four containing the new piece. Only the most recent placement needs evaluation because no other line can become newly winning.

## Application Flow

The Bevy world stores the domain `Match` as a resource. UI interaction emits a column-selection command rather than mutating board entities. One command-handling system calls the domain API; presentation systems then render cells, turn text, scores, result text, legal-column state, previews, and the winning-line treatment from the resulting resource.

Pointer interaction uses full-column hit targets so a touch or click does not require selecting a cell precisely. Keyboard keys 1 through 7 select columns directly, while left/right navigation and Enter or Space support focused selection. Input systems converge on the same column command. A short per-frame command guard ensures concurrent pointer activity commits at most one placement.

New Round is available after a completed round and preserves scores. Reset Match is always available, but after any progress it first opens an in-app confirmation panel. Presentation input is disabled behind the panel.

## Responsive Layout

The interface is built with Bevy UI. A safe-area root contains a compact score/turn header, a board region, feedback text, and session controls. The board maintains a 7:6 aspect ratio and takes the largest size allowed by the available width and height. Portrait uses a vertical flow; wider layouts may place status and controls beside the board.

Layout is derived continuously from the primary window dimensions. Re-layout changes only UI style and dimensions; the domain resource is never recreated. Platform safe-area values enter through a resource with zero defaults on desktop so native integrations can provide insets without changing layout logic.

## Presentation And Assets

The initial release uses procedural UI shapes and text, avoiding runtime asset downloads. Red and yellow pieces use both distinct color and light/dark value, selectable columns have explicit hover/focus treatment, and winning pieces receive a high-contrast border. Result and rejection feedback are textual as well as visual.

If an optional font or presentation asset is unavailable, the app retains a valid domain and either uses built-in presentation behavior or surfaces a presentation error. No asset callback can issue a domain placement.

## Verification

Domain integration tests cover initial state, gravity, turn order, invalid columns, all win axes, draw detection, scoring, reset behavior, and post-completion rejection. Small app-level tests exercise shared command dispatch and responsive layout calculations without opening a native window. `cargo fmt`, Clippy with warnings denied, and all-target/all-feature tests are the release gates.

## Tradeoffs

- A fixed board array is less generic than a dynamic board but directly encodes the scoped classic rules and removes invalid board dimensions.
- Presentation synchronization may redraw simple UI state after commands; with 42 cells this is clearer and safer than maintaining a second incremental game model.
- Native Android and iOS packaging metadata is deferred. The crate and input/layout architecture remain native-build-ready, while this change verifies the host application and pure domain.
