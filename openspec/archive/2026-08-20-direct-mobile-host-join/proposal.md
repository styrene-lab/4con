# Direct Mobile Host and Join

## Intent

Let two 4con application instances establish a real Reticulum/LXMF game connection directly over TCP without a hub or centralized game service. One instance hosts a listener and shares a compact connection ticket; the other joins from that ticket and starts the existing identity-bound invitation flow.

The game must own the operational `styrened::mobile::MobileNode` for the application lifetime instead of requiring an externally assembled daemon. Startup and shutdown must keep Reticulum work off the Bevy update thread, preserve local play as the default, and expose actionable network state to the existing UI.

## Scope

- A versioned, QR-safe direct connection ticket containing a reachable TCP address and host LXMF delivery destination.
- Host and join mobile runtime profiles backed by `MobileNode` and one retained Tokio runtime.
- Host ticket reporting, join invitation submission, pending invitation acceptance, and explicit transport shutdown.
- Desktop command-line launch options as the first host integration seam for exercising the same Rust API used by future native shells.
- Real two-node tests using ephemeral loopback TCP and no propagation hub.

This change excludes QR camera integration, LAN address discovery, internet NAT traversal, BLE and AutoInterface, Android/iOS project metadata, app-store packaging, and network rematches.

## Success Criteria

- A host booted on `127.0.0.1:0` produces a parseable ticket containing its actual listener and delivery destination.
- A joiner booted from that ticket connects, announces, and exchanges the existing 4con invitation and acceptance over LXMF without a hub.
- The host can accept a pending invitation through a visible game action and both reducers bind the same identities to the same colors.
- Invalid tickets and unusable wildcard advertised addresses fail before a node starts.
- Application shutdown explicitly stops the mobile node transport.
- Local play still launches with no mobile runtime when no direct-connect options are supplied.
