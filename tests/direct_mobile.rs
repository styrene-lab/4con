use std::net::SocketAddr;
use std::thread;
use std::time::{Duration, Instant};

use fourcon::network::bridge::{BridgeEvent, StyreneBridge};
use fourcon::network::mobile::{
    DirectConnectTicket, DirectLaunchOptions, DirectMobileConfig, DirectMobileNode, TicketError,
};
use fourcon::network::session::{PeerSession, SessionIds, SessionStatus};
use tempfile::tempdir;

const HOST_DELIVERY: &str = "11111111111111111111111111111111";

#[test]
fn direct_connection_ticket_round_trips() {
    let ticket = DirectConnectTicket::new("127.0.0.1:4242".parse().unwrap(), HOST_DELIVERY)
        .expect("valid direct ticket");

    assert_eq!(
        DirectConnectTicket::decode(&ticket.encode()).unwrap(),
        ticket
    );
}

#[test]
fn direct_connection_ticket_rejects_wildcard_and_malformed_destination() {
    assert_eq!(
        DirectConnectTicket::new("0.0.0.0:4242".parse().unwrap(), HOST_DELIVERY).unwrap_err(),
        TicketError::WildcardAddress
    );
    assert_eq!(
        DirectConnectTicket::new("127.0.0.1:4242".parse().unwrap(), "not-a-hash").unwrap_err(),
        TicketError::InvalidDeliveryHash
    );
}

#[test]
fn direct_mobile_host_and_join_accept_a_peer_session_without_hub() {
    let host_dir = tempdir().unwrap();
    let join_dir = tempdir().unwrap();
    let mut host = DirectMobileNode::boot(DirectMobileConfig::host(
        host_dir.path().join("config"),
        host_dir.path().join("data"),
        "127.0.0.1:0".parse().unwrap(),
        None,
        Some("4con host".into()),
    ))
    .expect("boot direct host");
    let ticket = host.ticket().expect("host ticket");
    let mut join = DirectMobileNode::boot(DirectMobileConfig::join(
        join_dir.path().join("config"),
        join_dir.path().join("data"),
        ticket.clone(),
        Some("4con join".into()),
    ))
    .expect("boot direct joiner");

    let host_bridge = StyreneBridge::spawn(host.daemon(), 8).unwrap();
    let join_bridge = StyreneBridge::spawn(join.daemon(), 8).unwrap();
    let ids = SessionIds::new(
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
        "cccccccccccccccccccccccccccccccc",
    );
    let (mut join_session, invitation) =
        PeerSession::host(join.local_peer(), &ticket.delivery_hash, ids);
    join_bridge.submit(invitation).unwrap();

    let invitation = receive_inbound(&host_bridge, Duration::from_secs(15));
    let (host_session, acceptance) = PeerSession::accept_invitation(
        host.local_peer(),
        invitation,
        "dddddddddddddddddddddddddddddddd",
    )
    .expect("host accepts joined peer");
    host_bridge.submit(acceptance).unwrap();

    let acceptance = receive_inbound(&join_bridge, Duration::from_secs(15));
    join_session
        .receive(acceptance)
        .expect("joiner receives acceptance");

    assert_eq!(join_session.status(), SessionStatus::Active);
    assert_eq!(host_session.status(), SessionStatus::Active);
    assert_eq!(
        join_session.player_identity(join_session.local_player()),
        Some(join.local_peer().identity.as_str())
    );
    assert_eq!(
        host_session.player_identity(host_session.local_player()),
        Some(host.local_peer().identity.as_str())
    );

    drop(host_bridge);
    drop(join_bridge);
    host.shutdown().expect("shut down host");
    join.shutdown().expect("shut down joiner");
}

fn receive_inbound(
    bridge: &StyreneBridge,
    timeout: Duration,
) -> fourcon::network::session::InboundMessage {
    let deadline = Instant::now() + timeout;
    loop {
        match bridge.try_receive() {
            Ok(BridgeEvent::Inbound(message)) => return message,
            Ok(BridgeEvent::Failed(error)) => panic!("LXMF bridge failed: {error}"),
            Ok(_) | Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                panic!("LXMF bridge disconnected")
            }
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for direct LXMF message"
        );
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn wildcard_host_requires_concrete_advertised_address() {
    let root = tempdir().unwrap();
    let error = DirectMobileNode::boot(DirectMobileConfig::host(
        root.path().join("config"),
        root.path().join("data"),
        "0.0.0.0:0".parse::<SocketAddr>().unwrap(),
        None,
        None,
    ))
    .unwrap_err();

    assert_eq!(
        error.to_string(),
        "wildcard host bind requires an advertised address"
    );
}

#[test]
fn launch_options_preserve_local_default_and_parse_host_or_join() {
    assert_eq!(
        DirectLaunchOptions::parse(Vec::<String>::new()).unwrap(),
        DirectLaunchOptions::Local
    );
    assert!(matches!(
        DirectLaunchOptions::parse(["--host", "127.0.0.1:0"]).unwrap(),
        DirectLaunchOptions::Host { bind_address, .. }
            if bind_address == "127.0.0.1:0".parse::<SocketAddr>().unwrap()
    ));
    let ticket =
        DirectConnectTicket::new("127.0.0.1:4242".parse().unwrap(), HOST_DELIVERY).unwrap();
    assert!(matches!(
        DirectLaunchOptions::parse(["--join", &ticket.encode()]).unwrap(),
        DirectLaunchOptions::Join { ticket: parsed, .. } if parsed == ticket
    ));
}
