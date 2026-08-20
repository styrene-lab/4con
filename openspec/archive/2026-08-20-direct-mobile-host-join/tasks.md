# Direct Mobile Host and Join Tasks

## 1. Portable connection ticket
<!-- specs: direct-connect -->
- [x] 1.1 Add failing round-trip and invalid-ticket tests
- [x] 1.2 Implement versioned QR-safe ticket encoding and strict validation
- [x] 1.3 Require a concrete advertised address for wildcard host listeners

## 2. Owned mobile runtime
<!-- specs: direct-connect -->
- [x] 2.1 Add failing host and join configuration tests
- [x] 2.2 Implement retained `MobileNode` and Tokio runtime ownership
- [x] 2.3 Expose local peer metadata, host ticket, daemon, announce, and explicit shutdown

## 3. End-to-end direct session
<!-- specs: direct-connect -->
- [x] 3.1 Register and add a failing two-node no-hub host/join test
- [x] 3.2 Boot a join TCP client from the host ticket and submit the existing invitation
- [x] 3.3 Accept the invitation and assert matching identity-to-color bindings

## 4. Bevy host integration
<!-- specs: direct-connect -->
- [x] 4.1 Add launch option parsing while preserving no-option local play
- [x] 4.2 Attach direct runtime state and display the host ticket or join status
- [x] 4.3 Add the host acceptance action and explicit application-exit shutdown

## 5. Verification
<!-- specs: direct-connect -->
- [x] 5.1 Run formatting with no changes required
- [x] 5.2 Run Clippy for all targets and features with warnings denied
- [x] 5.3 Run all target and feature tests including real direct mobile delivery
