# Dialable Computer Opponent Tasks

## 1. Difficulty and legal move generation
<!-- specs: computer-opponent -->
- [x] 1.1 Add failing bounded-difficulty and legal-move tests
- [x] 1.2 Implement difficulty mapping, legal columns, and deterministic beginner variation

## 2. Tactical and searched play
<!-- specs: computer-opponent -->
- [x] 2.1 Add failing immediate win, mandatory block, and center-opening tests
- [x] 2.2 Implement tactical prechecks and center-aware evaluation
- [x] 2.3 Implement alpha-beta search, transposition caching, and bounded iterative deepening
- [x] 2.4 Add strongest-versus-beginner regression games for upper levels

## 3. Local game integration
<!-- specs: computer-opponent -->
- [x] 3.1 Add computer resource and compact difficulty controls
- [x] 3.2 Gate human input while computer-controlled Yellow is active
- [x] 3.3 Add delayed automatic Yellow placement and status feedback
- [x] 3.4 Preserve local two-player default and network authority

## 4. Verification
<!-- specs: computer-opponent -->
- [x] 4.1 Run focused AI and application tests
- [x] 4.2 Run formatting, shell checks, and warning-denied Clippy
- [x] 4.3 Run all targets and features including the two-process playtest
