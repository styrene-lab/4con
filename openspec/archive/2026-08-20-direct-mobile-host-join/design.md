# Direct Mobile Host and Join Design

## Runtime boundary

4con is itself a Rust/Bevy application, so it consumes `styrened::mobile::MobileNode` directly rather than calling its UniFFI wrapper back through an FFI boundary. The wrapper remains the integration surface for future Swift or Kotlin hosts, while the direct Rust API is the smaller and safer boundary for the current executable. `DirectMobileNode` owns both the node and a multi-thread Tokio runtime, exports the node's `DaemonFacade` to `PeerPlay`, and performs explicit shutdown before dropping the runtime.

Boot is performed before Bevy starts its render loop. LXMF send and receive work remains on the existing `StyreneBridge` worker, so no network call is added to an update system. Host and join errors therefore fail startup with a concrete message rather than leaving a partially attached UI.

## Connection ticket

The ticket is compact versioned JSON encoded as URL-safe base64 with a `4con1:` prefix. Its payload contains the host TCP address and host delivery destination. The decoder validates the prefix, exact schema, socket address, non-wildcard IP, and 16-byte lowercase-or-uppercase hex destination. A host bound to port zero uses the actual bound port. Wildcard listeners require an explicit concrete advertised address because `0.0.0.0` and `[::]` cannot be dialed by another phone.

## Session direction

The existing protocol's initiator is Red and must know the remote delivery destination. A host ticket naturally gives the joiner that destination before the host knows the joiner's destination. The joiner therefore invokes the existing `PeerSession::host` operation and sends the invitation; the listening instance accepts it. Product labels remain Host and Join and do not promise a color. No protocol revision or unauthenticated discovery heuristic is required.

## Application integration

The executable accepts mutually exclusive `--host BIND_ADDRESS` and `--join TICKET` options, plus storage and advertised-address options. This is an exercisable desktop seam and maps directly to future native host controls. Direct startup creates a pre-attached `PeerPlay` resource. Join startup queues a random existing invitation immediately. Host startup displays the shareable ticket in network status and enables an `ACCEPT PEER` action once an invitation arrives.

The application retains `DirectMobileNode` as a resource. An exit system takes and shuts down the node exactly once. With no direct option, no runtime resource is inserted and all existing local behavior remains unchanged.

## Verification

Pure tests cover ticket round trips and rejection. A real integration test boots two `MobileNode`-backed game runtimes on loopback with independent temporary storage, joins from the host ticket, and proves invitation plus acceptance source attribution through `StyreneBridge`. Existing all-target and all-feature checks protect local play and reducer behavior.
