use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use fourcon::domain::{COLUMNS, Coordinate, Player, ROWS, RoundResult};
use fourcon::network::bridge::{BridgeEvent, StyreneBridge};
use fourcon::network::mobile::{DirectConnectTicket, DirectMobileConfig, DirectMobileNode};
use fourcon::network::protocol::MessageBody;
use fourcon::network::session::{
    InboundMessage, PeerSession, SessionEffect, SessionIds, SessionStatus,
};
use serde::Serialize;

const COLUMNS_BY_PLY: [usize; 7] = [0, 0, 1, 1, 2, 2, 3];
const PEER_TIMEOUT: Duration = Duration::from_secs(25);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
enum Role {
    Host,
    Join,
}

#[derive(Debug)]
enum Mode {
    Host,
    Join(DirectConnectTicket),
}

#[derive(Debug)]
struct Options {
    mode: Mode,
    storage_root: PathBuf,
}

#[derive(Serialize)]
struct Event<'a> {
    role: Role,
    event: &'a str,
    ply: Option<u8>,
}

#[derive(Serialize)]
struct ResultRecord {
    role: Role,
    winner: &'static str,
    moves: usize,
    digest: String,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("PLAYTEST_ERROR {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let options = parse_options(std::env::args().skip(1))?;
    let role = match options.mode {
        Mode::Host => Role::Host,
        Mode::Join(_) => Role::Join,
    };
    let config_dir = options.storage_root.join("config");
    let data_dir = options.storage_root.join("data");
    let config = match &options.mode {
        Mode::Host => DirectMobileConfig::host(
            config_dir,
            data_dir,
            "127.0.0.1:0".parse()?,
            None,
            Some("4con playtest host".into()),
        ),
        Mode::Join(ticket) => DirectMobileConfig::join(
            config_dir,
            data_dir,
            ticket.clone(),
            Some("4con playtest join".into()),
        ),
    };
    let mut node = DirectMobileNode::boot(config)?;

    if role == Role::Host {
        println!(
            "PLAYTEST_TICKET {}",
            node.ticket().expect("host has ticket").encode()
        );
        io::stdout().flush()?;
    }

    let bridge = StyreneBridge::spawn(node.daemon(), 32)?;
    emit_event(role, "transport_ready", None);
    let deadline = Instant::now() + PEER_TIMEOUT;
    let mut final_ack_message = None;
    let mut final_ack_sent = false;
    let mut final_ack_received = false;
    let mut local_pending = false;
    let mut next_message = 1_u128;

    let mut session = match &options.mode {
        Mode::Host => {
            let invitation = wait_for_invitation(&bridge, deadline)?;
            emit_event(role, "invitation_received", None);
            let (session, acceptance) = PeerSession::accept_invitation(
                node.local_peer(),
                invitation,
                message_id(&mut next_message),
            )
            .map_err(session_error)?;
            bridge.submit(acceptance).map_err(submit_error)?;
            emit_event(role, "invitation_accepted", None);
            session
        }
        Mode::Join(ticket) => {
            let (session, invitation) = PeerSession::host(
                node.local_peer(),
                &ticket.delivery_hash,
                SessionIds::random(),
            );
            bridge.submit(invitation).map_err(submit_error)?;
            emit_event(role, "invitation_sent", None);
            session
        }
    };

    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "peer playtest timed out").into());
        }

        if session.status() == SessionStatus::Active
            && session.game().round().result() == RoundResult::InProgress
            && session.game().round().active_player() == session.local_player()
            && !local_pending
        {
            let ply = occupied_cells(&session);
            let column = *COLUMNS_BY_PLY
                .get(ply)
                .ok_or_else(|| io::Error::other("playtest exceeded configured move sequence"))?;
            let effects = session
                .local_turn(column, message_id(&mut next_message))
                .map_err(session_error)?;
            local_pending = true;
            emit_event(role, "turn_submitted", Some(ply as u8));
            submit_effects(
                role,
                &bridge,
                effects,
                &mut local_pending,
                &mut final_ack_received,
                &mut final_ack_message,
            )?;
        }

        match bridge.try_receive() {
            Ok(BridgeEvent::Inbound(inbound)) => {
                let effects = session.receive(inbound).map_err(session_error)?;
                submit_effects(
                    role,
                    &bridge,
                    effects,
                    &mut local_pending,
                    &mut final_ack_received,
                    &mut final_ack_message,
                )?;
            }
            Ok(BridgeEvent::Sent {
                protocol_message_id,
                ..
            }) => {
                if final_ack_message.as_deref() == Some(&protocol_message_id) {
                    final_ack_sent = true;
                    emit_event(role, "winning_acknowledgement_sent", Some(6));
                }
            }
            Ok(BridgeEvent::DecodeRejected(error)) => {
                return Err(
                    io::Error::other(format!("bridge rejected envelope: {error:?}")).into(),
                );
            }
            Ok(BridgeEvent::Failed(error)) => {
                return Err(io::Error::other(format!("bridge failed: {error}")).into());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => thread::sleep(Duration::from_millis(10)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err(io::Error::other("bridge disconnected").into());
            }
        }

        let complete = match role {
            Role::Host => final_ack_sent,
            Role::Join => final_ack_received,
        };
        if complete {
            break;
        }
    }

    let winner = match session.game().round().result() {
        RoundResult::Won {
            winner: Player::Red,
            ..
        } => "red",
        result => {
            return Err(io::Error::other(format!("unexpected final result: {result:?}")).into());
        }
    };
    let result = ResultRecord {
        role,
        winner,
        moves: occupied_cells(&session),
        digest: session.state_digest(),
    };
    println!("PLAYTEST_RESULT {}", serde_json::to_string(&result)?);
    io::stdout().flush()?;

    drop(bridge);
    node.shutdown()?;
    Ok(())
}

fn wait_for_invitation(
    bridge: &StyreneBridge,
    deadline: Instant,
) -> Result<InboundMessage, Box<dyn std::error::Error>> {
    loop {
        if Instant::now() >= deadline {
            return Err(io::Error::new(io::ErrorKind::TimedOut, "invitation timed out").into());
        }
        match bridge.try_receive() {
            Ok(BridgeEvent::Inbound(inbound))
                if matches!(inbound.envelope.body, MessageBody::Invite { .. }) =>
            {
                return Ok(inbound);
            }
            Ok(BridgeEvent::Inbound(_)) | Ok(BridgeEvent::Sent { .. }) => {}
            Ok(BridgeEvent::DecodeRejected(error)) => {
                return Err(
                    io::Error::other(format!("bridge rejected envelope: {error:?}")).into(),
                );
            }
            Ok(BridgeEvent::Failed(error)) => {
                return Err(io::Error::other(format!("bridge failed: {error}")).into());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => thread::sleep(Duration::from_millis(10)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                return Err(io::Error::other("bridge disconnected").into());
            }
        }
    }
}

fn submit_effects(
    role: Role,
    bridge: &StyreneBridge,
    effects: Vec<SessionEffect>,
    local_pending: &mut bool,
    final_ack_received: &mut bool,
    final_ack_message: &mut Option<String>,
) -> Result<(), Box<dyn std::error::Error>> {
    for effect in effects {
        match effect {
            SessionEffect::Send(message) => {
                if matches!(
                    message.envelope.body,
                    MessageBody::Acknowledgement { ply: 6, .. }
                ) {
                    *final_ack_message = Some(message.envelope.message_id.clone());
                }
                bridge.submit(message).map_err(submit_error)?;
            }
            SessionEffect::TurnApplied { ply, .. } => {
                emit_event(role, "remote_turn_applied", Some(ply));
            }
            SessionEffect::TurnAcknowledged { ply } => {
                *local_pending = false;
                if ply == 6 {
                    *final_ack_received = true;
                    emit_event(role, "winning_turn_acknowledged", Some(ply));
                }
            }
            SessionEffect::Duplicate { .. } | SessionEffect::Buffered { .. } => {}
            SessionEffect::Rejected(error) => return Err(session_error(error)),
        }
    }
    Ok(())
}

fn occupied_cells(session: &PeerSession) -> usize {
    (0..COLUMNS)
        .flat_map(|column| (0..ROWS).map(move |row| Coordinate { column, row }))
        .filter(|coordinate| session.game().round().cell(*coordinate).is_some())
        .count()
}

fn message_id(next: &mut u128) -> String {
    let id = format!("{next:032x}");
    *next += 1;
    id
}

fn emit_event(role: Role, event: &str, ply: Option<u8>) {
    let record = Event { role, event, ply };
    println!(
        "PLAYTEST_EVENT {}",
        serde_json::to_string(&record).expect("event serializes")
    );
}

fn session_error(error: fourcon::network::session::SessionError) -> Box<dyn std::error::Error> {
    io::Error::other(format!("session error: {error:?}")).into()
}

fn submit_error(error: fourcon::network::bridge::SubmitError) -> Box<dyn std::error::Error> {
    io::Error::other(format!("bridge submit error: {error:?}")).into()
}

fn parse_options<I, S>(arguments: I) -> Result<Options, Box<dyn std::error::Error>>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut arguments = arguments.into_iter().map(Into::into);
    let role = arguments
        .next()
        .ok_or_else(|| io::Error::other("expected host or join role"))?;
    let mut storage_root = None;
    let mut ticket = None;
    while let Some(argument) = arguments.next() {
        let value = arguments
            .next()
            .ok_or_else(|| io::Error::other(format!("missing value for {argument}")))?;
        match argument.as_str() {
            "--storage-root" => storage_root = Some(PathBuf::from(value)),
            "--ticket" => ticket = Some(DirectConnectTicket::decode(&value)?),
            _ => return Err(io::Error::other(format!("unknown option {argument}")).into()),
        }
    }
    let storage_root =
        storage_root.ok_or_else(|| io::Error::other("--storage-root is required"))?;
    let mode = match role.as_str() {
        "host" if ticket.is_none() => Mode::Host,
        "join" => Mode::Join(ticket.ok_or_else(|| io::Error::other("--ticket is required"))?),
        "host" => return Err(io::Error::other("host does not accept --ticket").into()),
        _ => return Err(io::Error::other("expected host or join role").into()),
    };
    Ok(Options { mode, storage_root })
}
