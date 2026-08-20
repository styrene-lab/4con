# Playtest Harness Delta

## ADDED Requirements

### Requirement: Playtest uses independent production peers

The harness shall launch separate host and join processes with isolated storage, connected through a direct TCP ticket and the production LXMF bridge.

#### Scenario: Coordinator establishes a match

Given the coordinator has started a host peer on an ephemeral loopback port
When the host emits its connection ticket and the coordinator starts the join peer
Then the joiner sends an invitation through LXMF
And the host accepts it through the identity-bound session reducer

### Requirement: Playtest exercises a complete acknowledged round

The peers shall automatically execute the deterministic columns `0,0,1,1,2,2,3`, submit every reducer send effect through LXMF, and process every acknowledgement before success.

#### Scenario: Red wins the playtest round

Given an active direct peer session
When both peers alternate the configured columns
Then both boards contain seven placements
And both peers report Red as winner
And the Red peer observes acknowledgement of the winning move

### Requirement: Coordinator validates convergence and failure

The coordinator shall bound execution time, retain child logs on failure, and compare machine-readable final results from both peers.

#### Scenario: Both peers converge

Given both child processes exit successfully
When the coordinator reads their result records
Then both records contain the same state digest, winner, and move count
And the coordinator exits successfully

#### Scenario: A child stalls or diverges

Given either peer exceeds the timeout, exits nonzero, omits a result, or reports a different digest
When the coordinator validates the run
Then it exits nonzero
And prints both child log paths for diagnosis
