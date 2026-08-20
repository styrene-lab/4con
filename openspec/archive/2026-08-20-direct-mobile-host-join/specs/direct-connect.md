# Direct Connect Delta

## ADDED Requirements

### Requirement: Connection tickets are portable and validated

The game shall encode a versioned direct connection ticket containing exactly one reachable TCP socket address and one LXMF delivery destination. Decoding shall reject unsupported versions, malformed addresses, wildcard addresses, and malformed delivery hashes before transport startup.

#### Scenario: Host ticket round trips

Given a host has bound a concrete ephemeral TCP listener and created an LXMF delivery destination
When the game encodes and decodes its direct connection ticket
Then the decoded address equals the actual listener
And the decoded delivery destination equals the host destination

#### Scenario: Unusable ticket is rejected

Given ticket text contains a wildcard TCP address or malformed delivery destination
When the game decodes the ticket
Then decoding fails with a specific validation error
And no mobile node is started

### Requirement: Host and join use direct mobile transport profiles

The game shall own an operational `MobileNode` configured as a TCP server for hosting or a TCP client for joining. Both profiles shall run without a propagation hub and expose a daemon compatible with the existing non-blocking LXMF bridge.

#### Scenario: Host reports direct connection ticket

Given the game starts in host mode with a concrete TCP bind address
When the mobile node finishes booting
Then the game reports a ticket containing the actual bound address
And announces the host delivery destination

#### Scenario: Joiner initiates existing peer session

Given a host ticket and a joiner with separate identity and storage
When the joiner boots from the ticket and starts peer play
Then it sends the existing 4con invitation to the host delivery destination
And the invitation advertises the joiner's delivery destination

### Requirement: Direct lifecycle remains host controlled

The game shall retain the mobile node and Tokio runtime for as long as direct play is active and shall explicitly stop transport interfaces on application shutdown. Local play shall remain the startup behavior when no direct mode is configured.

#### Scenario: Application exits direct play

Given a host or join mobile node is active
When the application receives its exit event
Then the game dispatches mobile node shutdown
And the direct transport listener stops accepting connections

#### Scenario: Application starts without direct options

Given no host or join launch option is present
When the application starts
Then no mobile node is booted
And the existing local game remains playable

### Requirement: Host can accept a join invitation

The game UI shall expose an acceptance action when direct hosting receives a valid 4con invitation. Acceptance shall use the existing identity-bound reducer and update visible network status.

#### Scenario: Host accepts direct joiner

Given the host has received a valid invitation from the joined node
When the host activates the acceptance action
Then an acceptance is sent to the invitation source delivery destination
And both peers enter an active session with matching identity-to-color bindings
