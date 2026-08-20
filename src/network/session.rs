use sha2::{Digest, Sha256};

use crate::domain::{COLUMNS, Coordinate, Match, PlacementError, Player, ROWS, RoundResult};

use super::protocol::{Envelope, MessageBody};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PeerAddress {
    pub identity: String,
    pub delivery: String,
}

impl PeerAddress {
    pub fn new(identity: impl Into<String>, delivery: impl Into<String>) -> Self {
        Self {
            identity: identity.into(),
            delivery: delivery.into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SessionIds {
    pub game_id: String,
    pub invitation_id: String,
    pub nonce: String,
}

impl SessionIds {
    pub fn new(
        game_id: impl Into<String>,
        invitation_id: impl Into<String>,
        nonce: impl Into<String>,
    ) -> Self {
        Self {
            game_id: game_id.into(),
            invitation_id: invitation_id.into(),
            nonce: nonce.into(),
        }
    }

    pub fn random() -> Self {
        Self::new(random_id(), random_id(), random_id())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InboundMessage {
    pub source_identity: String,
    pub envelope: Envelope,
}

impl InboundMessage {
    pub fn new(source_identity: impl Into<String>, envelope: Envelope) -> Self {
        Self {
            source_identity: source_identity.into(),
            envelope,
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutboundMessage {
    pub destination: String,
    pub envelope: Envelope,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SessionStatus {
    Inviting,
    Active,
    Synchronizing,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionEffect {
    Send(OutboundMessage),
    TurnApplied { ply: u8, column: u8 },
    TurnAcknowledged { ply: u8 },
    Duplicate { ply: u8 },
    Buffered { ply: u8 },
    Rejected(SessionError),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SessionError {
    NotInvitation,
    NotActive,
    WrongGame,
    WrongNonce,
    WrongSource,
    WrongPlayer,
    WrongRound,
    UnexpectedPly,
    StateMismatch,
    InvalidMove(PlacementError),
    PendingAcknowledgement,
    InvalidSynchronization,
}

#[derive(Clone, Debug)]
struct PendingTurn {
    ply: u8,
    message_id: String,
    after_digest: String,
}

#[derive(Clone, Debug)]
pub struct PeerSession {
    local: PeerAddress,
    players: [Option<PeerAddress>; 2],
    remote_delivery: String,
    game_id: String,
    nonce: String,
    status: SessionStatus,
    game: Match,
    round: u32,
    columns: Vec<u8>,
    pending: Option<PendingTurn>,
    buffered: Option<InboundMessage>,
}

impl PeerSession {
    pub fn host(
        local: PeerAddress,
        remote_delivery: impl Into<String>,
        ids: SessionIds,
    ) -> (Self, OutboundMessage) {
        let remote_delivery = remote_delivery.into();
        let invitation =
            Envelope::invite(&ids.game_id, ids.invitation_id, &local.delivery, &ids.nonce);
        let session = Self {
            players: [Some(local.clone()), None],
            local,
            remote_delivery: remote_delivery.clone(),
            game_id: ids.game_id,
            nonce: ids.nonce,
            status: SessionStatus::Inviting,
            game: Match::new(),
            round: 0,
            columns: Vec::new(),
            pending: None,
            buffered: None,
        };
        (
            session,
            OutboundMessage {
                destination: remote_delivery,
                envelope: invitation,
            },
        )
    }

    pub fn accept_invitation(
        local: PeerAddress,
        invitation: InboundMessage,
        acceptance_id: impl Into<String>,
    ) -> Result<(Self, OutboundMessage), SessionError> {
        let MessageBody::Invite {
            red_delivery,
            nonce,
        } = &invitation.envelope.body
        else {
            return Err(SessionError::NotInvitation);
        };
        let red = PeerAddress::new(&invitation.source_identity, red_delivery);
        let acceptance = Envelope::accept(
            &invitation.envelope.game_id,
            acceptance_id,
            &local.delivery,
            nonce,
        );
        let session = Self {
            local: local.clone(),
            players: [Some(red), Some(local)],
            remote_delivery: red_delivery.clone(),
            game_id: invitation.envelope.game_id,
            nonce: nonce.clone(),
            status: SessionStatus::Active,
            game: Match::new(),
            round: 0,
            columns: Vec::new(),
            pending: None,
            buffered: None,
        };
        Ok((
            session,
            OutboundMessage {
                destination: red_delivery.clone(),
                envelope: acceptance,
            },
        ))
    }

    pub const fn status(&self) -> SessionStatus {
        self.status
    }

    pub const fn game(&self) -> &Match {
        &self.game
    }

    pub fn local_player(&self) -> Player {
        if self.players[0].as_ref() == Some(&self.local) {
            Player::Red
        } else {
            Player::Yellow
        }
    }

    pub fn player_identity(&self, player: Player) -> Option<&str> {
        self.player(player).map(|peer| peer.identity.as_str())
    }

    pub fn state_digest(&self) -> String {
        digest_match(&self.game, self.round)
    }

    pub fn receive(&mut self, inbound: InboundMessage) -> Result<Vec<SessionEffect>, SessionError> {
        if inbound.envelope.game_id != self.game_id {
            return Err(SessionError::WrongGame);
        }

        match &inbound.envelope.body {
            MessageBody::Accept {
                yellow_delivery,
                nonce,
            } => self.receive_acceptance(&inbound.source_identity, yellow_delivery, nonce),
            MessageBody::Turn { .. } => self.receive_turn(inbound),
            MessageBody::Acknowledgement {
                round,
                ply,
                after_digest,
            } => self.receive_acknowledgement(&inbound.source_identity, *round, *ply, after_digest),
            MessageBody::SyncRequest { .. } | MessageBody::SyncState { .. } => {
                self.receive_synchronization(inbound)
            }
            MessageBody::Invite { .. } => Err(SessionError::NotInvitation),
        }
    }

    pub fn local_turn(
        &mut self,
        column: usize,
        message_id: impl Into<String>,
    ) -> Result<Vec<SessionEffect>, SessionError> {
        self.require_active()?;
        if self.pending.is_some() {
            return Err(SessionError::PendingAcknowledgement);
        }
        if self.game.round().active_player() != self.local_player() {
            return Err(SessionError::WrongPlayer);
        }

        let ply = self.columns.len() as u8;
        let before_digest = self.state_digest();
        self.game.place(column).map_err(SessionError::InvalidMove)?;
        self.columns.push(column as u8);
        let after_digest = self.state_digest();
        let message_id = message_id.into();
        let envelope = Envelope::turn(
            &self.game_id,
            &message_id,
            self.round,
            ply,
            column as u8,
            before_digest,
        );
        self.pending = Some(PendingTurn {
            ply,
            message_id,
            after_digest,
        });
        let outbound = OutboundMessage {
            destination: self.remote_delivery.clone(),
            envelope,
        };
        let mut effects = vec![SessionEffect::Send(outbound)];
        if let Some(buffered) = self.buffered.take() {
            match self.receive_turn(buffered) {
                Ok(buffered_effects) => effects.extend(buffered_effects),
                Err(error) => effects.push(SessionEffect::Rejected(error)),
            }
        }
        Ok(effects)
    }

    fn receive_acceptance(
        &mut self,
        source: &str,
        yellow_delivery: &str,
        nonce: &str,
    ) -> Result<Vec<SessionEffect>, SessionError> {
        if nonce != self.nonce {
            return Err(SessionError::WrongNonce);
        }
        if self.status == SessionStatus::Active {
            return if self.player_identity(Player::Yellow) == Some(source) {
                Ok(Vec::new())
            } else {
                Err(SessionError::WrongSource)
            };
        }
        if yellow_delivery != self.remote_delivery {
            return Err(SessionError::WrongSource);
        }
        self.players[1] = Some(PeerAddress::new(source, yellow_delivery));
        self.status = SessionStatus::Active;
        Ok(Vec::new())
    }

    fn receive_turn(
        &mut self,
        inbound: InboundMessage,
    ) -> Result<Vec<SessionEffect>, SessionError> {
        self.require_active()?;
        self.require_remote_source(&inbound.source_identity)?;
        let MessageBody::Turn {
            round,
            ply,
            column,
            before_digest,
        } = inbound.envelope.body.clone()
        else {
            unreachable!();
        };
        if round != self.round {
            return Err(SessionError::WrongRound);
        }

        let expected_ply = self.columns.len() as u8;
        if ply < expected_ply {
            let acknowledgement = self.acknowledgement(ply, self.digest_after_ply(ply)?);
            return Ok(vec![
                SessionEffect::Duplicate { ply },
                SessionEffect::Send(acknowledgement),
            ]);
        }
        if ply == expected_ply.saturating_add(1) && self.buffered.is_none() {
            self.buffered = Some(inbound);
            return Ok(vec![SessionEffect::Buffered { ply }]);
        }
        if ply != expected_ply {
            return Err(SessionError::UnexpectedPly);
        }
        if self.game.round().active_player() == self.local_player() {
            return Err(SessionError::WrongPlayer);
        }
        if before_digest != self.state_digest() {
            self.status = SessionStatus::Synchronizing;
            return Ok(vec![SessionEffect::Send(
                self.sync_request(&inbound.envelope.message_id),
            )]);
        }

        self.game
            .place(usize::from(column))
            .map_err(SessionError::InvalidMove)?;
        self.columns.push(column);
        let acknowledgement = self.acknowledgement(ply, self.state_digest());
        Ok(vec![
            SessionEffect::TurnApplied { ply, column },
            SessionEffect::Send(acknowledgement),
        ])
    }

    fn receive_acknowledgement(
        &mut self,
        source: &str,
        round: u32,
        ply: u8,
        after_digest: &str,
    ) -> Result<Vec<SessionEffect>, SessionError> {
        self.require_remote_source(source)?;
        if round != self.round {
            return Err(SessionError::WrongRound);
        }
        let Some(pending) = &self.pending else {
            return Ok(vec![SessionEffect::Duplicate { ply }]);
        };
        if pending.ply != ply {
            return Err(SessionError::UnexpectedPly);
        }
        if pending.after_digest != after_digest {
            self.status = SessionStatus::Synchronizing;
            return Ok(vec![SessionEffect::Send(
                self.sync_request(&pending.message_id),
            )]);
        }
        self.pending = None;
        Ok(vec![SessionEffect::TurnAcknowledged { ply }])
    }

    fn receive_synchronization(
        &mut self,
        inbound: InboundMessage,
    ) -> Result<Vec<SessionEffect>, SessionError> {
        self.require_remote_source(&inbound.source_identity)?;
        match &inbound.envelope.body {
            MessageBody::SyncRequest { .. } => {
                let response = Envelope::sync_state(
                    &self.game_id,
                    &inbound.envelope.message_id,
                    self.round,
                    self.columns.clone(),
                    self.state_digest(),
                );
                Ok(vec![SessionEffect::Send(OutboundMessage {
                    destination: self.remote_delivery.clone(),
                    envelope: response,
                })])
            }
            MessageBody::SyncState {
                round,
                columns,
                digest,
            } => {
                if *round != self.round {
                    return Err(SessionError::WrongRound);
                }
                let mut rebuilt = Match::new();
                for &column in columns {
                    rebuilt
                        .place(usize::from(column))
                        .map_err(|_| SessionError::InvalidSynchronization)?;
                }
                if digest_match(&rebuilt, *round) != *digest {
                    return Err(SessionError::InvalidSynchronization);
                }
                self.game = rebuilt;
                self.columns.clone_from(columns);
                self.pending = None;
                self.buffered = None;
                self.status = SessionStatus::Active;
                Ok(Vec::new())
            }
            _ => unreachable!(),
        }
    }

    fn acknowledgement(&self, ply: u8, after_digest: String) -> OutboundMessage {
        OutboundMessage {
            destination: self.remote_delivery.clone(),
            envelope: Envelope::acknowledgement(
                &self.game_id,
                format!("ack-{ply}"),
                self.round,
                ply,
                after_digest,
            ),
        }
    }

    fn sync_request(&self, message_id: &str) -> OutboundMessage {
        OutboundMessage {
            destination: self.remote_delivery.clone(),
            envelope: Envelope::sync_request(
                &self.game_id,
                format!("sync-{message_id}"),
                self.round,
                self.columns.len() as u8,
                self.state_digest(),
            ),
        }
    }

    fn require_active(&self) -> Result<(), SessionError> {
        if self.status == SessionStatus::Active {
            Ok(())
        } else {
            Err(SessionError::NotActive)
        }
    }

    fn require_remote_source(&self, source: &str) -> Result<(), SessionError> {
        let remote = self.local_player().other();
        if self.player_identity(remote) == Some(source) {
            Ok(())
        } else {
            Err(SessionError::WrongSource)
        }
    }

    fn player(&self, player: Player) -> Option<&PeerAddress> {
        let index = match player {
            Player::Red => 0,
            Player::Yellow => 1,
        };
        self.players[index].as_ref()
    }

    fn digest_after_ply(&self, ply: u8) -> Result<String, SessionError> {
        let mut game = Match::new();
        for &column in self.columns.iter().take(usize::from(ply) + 1) {
            game.place(usize::from(column))
                .map_err(|_| SessionError::InvalidSynchronization)?;
        }
        Ok(digest_match(&game, self.round))
    }
}

pub fn digest_match(game: &Match, round: u32) -> String {
    let mut bytes = Vec::with_capacity(64);
    bytes.extend_from_slice(b"4con-state-v1");
    bytes.extend_from_slice(&round.to_be_bytes());
    bytes.extend_from_slice(&game.score(Player::Red).to_be_bytes());
    bytes.extend_from_slice(&game.score(Player::Yellow).to_be_bytes());
    bytes.push(player_byte(game.round().active_player()));
    bytes.push(game.round().placed_count() as u8);
    match game.round().result() {
        RoundResult::InProgress => bytes.push(0),
        RoundResult::Won { winner, line } => {
            bytes.push(1);
            bytes.push(player_byte(winner));
            for coordinate in line {
                bytes.push(coordinate.column as u8);
                bytes.push(coordinate.row as u8);
            }
        }
        RoundResult::Draw => bytes.push(2),
    }
    for column in 0..COLUMNS {
        for row in 0..ROWS {
            bytes.push(match game.round().cell(Coordinate { column, row }) {
                None => 0,
                Some(player) => player_byte(player),
            });
        }
    }
    hex::encode(Sha256::digest(bytes))
}

const fn player_byte(player: Player) -> u8 {
    match player {
        Player::Red => 1,
        Player::Yellow => 2,
    }
}

fn random_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
