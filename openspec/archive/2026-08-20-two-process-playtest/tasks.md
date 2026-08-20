# Two Process Playtest Harness Tasks

## 1. Process contract
<!-- specs: playtest-harness -->
- [x] 1.1 Add and register a failing coordinator integration test
- [x] 1.2 Define prefixed ticket, progress, and final-result records

## 2. Headless peers
<!-- specs: playtest-harness -->
- [x] 2.1 Implement isolated host and join startup
- [x] 2.2 Drive invitation, acceptance, alternating turns, and acknowledgements through the existing reducer and bridge
- [x] 2.3 Require final winning-turn acknowledgement and emit converged result data

## 3. Coordinator
<!-- specs: playtest-harness -->
- [x] 3.1 Launch both peer processes and transfer the connection ticket
- [x] 3.2 Enforce timeout and retain diagnostic logs on failure
- [x] 3.3 Validate successful exits and identical winner, move count, and digest

## 4. Verification
<!-- specs: playtest-harness -->
- [x] 4.1 Run the process-level harness repeatedly
- [x] 4.2 Run formatting and warning-denied Clippy
- [x] 4.3 Run all targets and features tests
