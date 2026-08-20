use fourcon::domain::Player;
use fourcon::network::protocol::{Envelope, MessageBody};
use fourcon::network::session::{
    InboundMessage, OutboundMessage, PeerAddress, PeerSession, SessionEffect, SessionError,
    SessionIds, SessionStatus,
};

const RED_IDENTITY: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const RED_DELIVERY: &str = "11111111111111111111111111111111";
const YELLOW_IDENTITY: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const YELLOW_DELIVERY: &str = "22222222222222222222222222222222";
const GAME_ID: &str = "33333333333333333333333333333333";
const INVITE_ID: &str = "44444444444444444444444444444444";
const NONCE: &str = "55555555555555555555555555555555";

fn address(identity: &str, delivery: &str) -> PeerAddress {
    PeerAddress::new(identity, delivery)
}

fn active_pair() -> (PeerSession, PeerSession) {
    let (mut red, invitation) = PeerSession::host(
        address(RED_IDENTITY, RED_DELIVERY),
        YELLOW_DELIVERY,
        SessionIds::new(GAME_ID, INVITE_ID, NONCE),
    );
    let (yellow, acceptance) = PeerSession::accept_invitation(
        address(YELLOW_IDENTITY, YELLOW_DELIVERY),
        InboundMessage::new(RED_IDENTITY, invitation.envelope),
        "66666666666666666666666666666666",
    )
    .unwrap();
    red.receive(InboundMessage::new(YELLOW_IDENTITY, acceptance.envelope))
        .unwrap();
    (red, yellow)
}

fn sent(effects: Vec<SessionEffect>) -> Vec<OutboundMessage> {
    effects
        .into_iter()
        .filter_map(|effect| match effect {
            SessionEffect::Send(message) => Some(message),
            _ => None,
        })
        .collect()
}

fn exchange_turn(
    sender: &mut PeerSession,
    sender_identity: &str,
    receiver: &mut PeerSession,
    receiver_identity: &str,
    column: usize,
    sequence: usize,
) {
    let effects = sender
        .local_turn(column, format!("{sequence:032x}"))
        .unwrap();
    let turn = sent(effects).remove(0);
    let effects = receiver
        .receive(InboundMessage::new(sender_identity, turn.envelope))
        .unwrap();
    let acknowledgement = sent(effects).remove(0);
    sender
        .receive(InboundMessage::new(
            receiver_identity,
            acknowledgement.envelope,
        ))
        .unwrap();
}

#[test]
fn invitation_and_acceptance_bind_identities_and_colors() {
    let (mut red, invitation) = PeerSession::host(
        address(RED_IDENTITY, RED_DELIVERY),
        YELLOW_DELIVERY,
        SessionIds::new(GAME_ID, INVITE_ID, NONCE),
    );
    assert_eq!(invitation.destination, YELLOW_DELIVERY);
    assert!(matches!(
        invitation.envelope.body,
        MessageBody::Invite { .. }
    ));

    let (yellow, acceptance) = PeerSession::accept_invitation(
        address(YELLOW_IDENTITY, YELLOW_DELIVERY),
        InboundMessage::new(RED_IDENTITY, invitation.envelope),
        "66666666666666666666666666666666",
    )
    .unwrap();
    red.receive(InboundMessage::new(YELLOW_IDENTITY, acceptance.envelope))
        .unwrap();

    assert_eq!(red.status(), SessionStatus::Active);
    assert_eq!(yellow.status(), SessionStatus::Active);
    assert_eq!(red.local_player(), Player::Red);
    assert_eq!(yellow.local_player(), Player::Yellow);
    assert_eq!(red.player_identity(Player::Red), Some(RED_IDENTITY));
    assert_eq!(red.player_identity(Player::Yellow), Some(YELLOW_IDENTITY));
    assert_eq!(yellow.player_identity(Player::Red), Some(RED_IDENTITY));
    assert_eq!(
        yellow.player_identity(Player::Yellow),
        Some(YELLOW_IDENTITY)
    );
}

#[test]
fn established_session_rejects_acceptance_from_another_identity() {
    let (mut red, invitation) = PeerSession::host(
        address(RED_IDENTITY, RED_DELIVERY),
        YELLOW_DELIVERY,
        SessionIds::new(GAME_ID, INVITE_ID, NONCE),
    );
    let (_, acceptance) = PeerSession::accept_invitation(
        address(YELLOW_IDENTITY, YELLOW_DELIVERY),
        InboundMessage::new(RED_IDENTITY, invitation.envelope),
        "66666666666666666666666666666666",
    )
    .unwrap();
    red.receive(InboundMessage::new(
        YELLOW_IDENTITY,
        acceptance.envelope.clone(),
    ))
    .unwrap();

    let before = red.game().clone();
    let foreign = Envelope::accept(
        GAME_ID,
        "77777777777777777777777777777777",
        "99999999999999999999999999999999",
        NONCE,
    );
    assert!(
        red.receive(InboundMessage::new(
            "cccccccccccccccccccccccccccccccc",
            foreign
        ))
        .is_err()
    );
    assert_eq!(red.game(), &before);
}

#[test]
fn valid_turn_and_acknowledgement_converge() {
    let (mut red, mut yellow) = active_pair();

    exchange_turn(&mut red, RED_IDENTITY, &mut yellow, YELLOW_IDENTITY, 3, 7);

    assert_eq!(red.game(), yellow.game());
    assert_eq!(red.state_digest(), yellow.state_digest());
    assert_eq!(red.game().round().active_player(), Player::Yellow);
}

#[test]
fn wrong_or_foreign_player_cannot_mutate_match() {
    let (mut red, _) = active_pair();
    let before = red.game().clone();
    let turn = Envelope::turn(
        GAME_ID,
        "77777777777777777777777777777777",
        0,
        0,
        3,
        red.state_digest(),
    );

    assert_eq!(
        red.receive(InboundMessage::new(YELLOW_IDENTITY, turn.clone())),
        Err(SessionError::WrongPlayer)
    );
    assert_eq!(
        red.receive(InboundMessage::new(
            "cccccccccccccccccccccccccccccccc",
            turn
        )),
        Err(SessionError::WrongSource)
    );
    assert_eq!(red.game(), &before);
}

#[test]
fn duplicate_turn_is_acknowledged_without_second_placement() {
    let (mut red, mut yellow) = active_pair();
    let turn = sent(
        red.local_turn(2, "77777777777777777777777777777777")
            .unwrap(),
    )
    .remove(0);
    let first_effects = yellow
        .receive(InboundMessage::new(RED_IDENTITY, turn.envelope.clone()))
        .unwrap();
    let first_ack = sent(first_effects).remove(0);
    let after_first = yellow.game().clone();
    yellow
        .local_turn(4, "88888888888888888888888888888888")
        .unwrap();
    let before_duplicate = yellow.game().clone();

    let duplicate = yellow
        .receive(InboundMessage::new(RED_IDENTITY, turn.envelope))
        .unwrap();
    let duplicate_ack = sent(duplicate.clone()).remove(0);

    assert_ne!(yellow.game(), &after_first);
    assert_eq!(yellow.game(), &before_duplicate);
    assert_eq!(duplicate_ack.envelope.body, first_ack.envelope.body);
    assert!(
        duplicate
            .iter()
            .any(|effect| matches!(effect, SessionEffect::Duplicate { ply: 0 }))
    );
    assert!(
        duplicate
            .iter()
            .any(|effect| matches!(effect, SessionEffect::Send(_)))
    );
}

#[test]
fn future_remote_turn_waits_for_local_predecessor() {
    let (mut red, mut yellow) = active_pair();
    let first = sent(
        red.local_turn(0, "77777777777777777777777777777777")
            .unwrap(),
    )
    .remove(0);
    yellow
        .receive(InboundMessage::new(RED_IDENTITY, first.envelope))
        .unwrap();

    let mut projected = yellow.clone();
    projected
        .local_turn(1, "88888888888888888888888888888888")
        .unwrap();
    let future = Envelope::turn(
        GAME_ID,
        "99999999999999999999999999999999",
        0,
        2,
        0,
        projected.state_digest(),
    );
    let buffered = yellow
        .receive(InboundMessage::new(RED_IDENTITY, future))
        .unwrap();
    assert!(matches!(
        buffered.as_slice(),
        [SessionEffect::Buffered { ply: 2 }]
    ));
    assert_eq!(yellow.game().round().placed_count(), 1);

    let effects = yellow
        .local_turn(1, "88888888888888888888888888888888")
        .unwrap();

    assert_eq!(yellow.game().round().placed_count(), 3);
    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, SessionEffect::TurnApplied { ply: 2, .. }))
    );
}

#[test]
fn invalid_buffered_turn_does_not_discard_valid_local_outbound() {
    let (mut red, mut yellow) = active_pair();
    let first = sent(
        red.local_turn(0, "77777777777777777777777777777777")
            .unwrap(),
    )
    .remove(0);
    yellow
        .receive(InboundMessage::new(RED_IDENTITY, first.envelope))
        .unwrap();

    let mut projected = yellow.clone();
    projected
        .local_turn(1, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        .unwrap();
    let future = Envelope::turn(
        GAME_ID,
        "88888888888888888888888888888888",
        0,
        2,
        99,
        projected.state_digest(),
    );
    yellow
        .receive(InboundMessage::new(RED_IDENTITY, future))
        .unwrap();

    let effects = yellow
        .local_turn(1, "99999999999999999999999999999999")
        .unwrap();

    assert!(
        effects
            .iter()
            .any(|effect| matches!(effect, SessionEffect::Send(_)))
    );
    assert!(effects.iter().any(|effect| matches!(
        effect,
        SessionEffect::Rejected(SessionError::InvalidMove(
            fourcon::domain::PlacementError::ColumnOutOfRange
        ))
    )));
    assert_eq!(yellow.game().round().placed_count(), 2);
}

#[test]
fn state_mismatch_requests_sync_without_mutating_match() {
    let (_, mut yellow) = active_pair();
    let before = yellow.game().clone();
    let divergent = Envelope::turn(
        GAME_ID,
        "77777777777777777777777777777777",
        0,
        0,
        3,
        "incorrect",
    );

    let effects = yellow
        .receive(InboundMessage::new(RED_IDENTITY, divergent))
        .unwrap();

    assert_eq!(yellow.game(), &before);
    assert_eq!(yellow.status(), SessionStatus::Synchronizing);
    assert!(
        sent(effects)
            .iter()
            .any(|message| matches!(message.envelope.body, MessageBody::SyncRequest { .. }))
    );
}

#[test]
fn verified_sync_replay_atomically_converges_divergent_peer() {
    let (mut red, mut yellow) = active_pair();
    red.local_turn(4, "77777777777777777777777777777777")
        .unwrap();
    let divergent = Envelope::turn(
        GAME_ID,
        "88888888888888888888888888888888",
        0,
        0,
        4,
        "wrong-digest",
    );
    let request = sent(
        yellow
            .receive(InboundMessage::new(RED_IDENTITY, divergent))
            .unwrap(),
    )
    .remove(0);
    let state = sent(
        red.receive(InboundMessage::new(YELLOW_IDENTITY, request.envelope))
            .unwrap(),
    )
    .remove(0);

    yellow
        .receive(InboundMessage::new(RED_IDENTITY, state.envelope))
        .unwrap();

    assert_eq!(yellow.status(), SessionStatus::Active);
    assert_eq!(yellow.game(), red.game());
    assert_eq!(yellow.state_digest(), red.state_digest());
}

#[test]
fn invalid_sync_replay_does_not_partially_mutate_match() {
    let (_, mut yellow) = active_pair();
    let before = yellow.game().clone();
    let invalid = Envelope::sync_state(
        GAME_ID,
        "77777777777777777777777777777777",
        0,
        vec![0, 0, 1, 1, 2, 2, 3, 4],
        "not-a-valid-digest",
    );

    assert_eq!(
        yellow.receive(InboundMessage::new(RED_IDENTITY, invalid)),
        Err(SessionError::InvalidSynchronization)
    );
    assert_eq!(yellow.game(), &before);
}

#[test]
fn turn_more_than_one_ply_ahead_is_not_buffered() {
    let (_, mut yellow) = active_pair();
    let before = yellow.game().clone();
    let future = Envelope::turn(
        GAME_ID,
        "77777777777777777777777777777777",
        0,
        2,
        3,
        yellow.state_digest(),
    );

    assert_eq!(
        yellow.receive(InboundMessage::new(RED_IDENTITY, future)),
        Err(SessionError::UnexpectedPly)
    );
    assert_eq!(yellow.game(), &before);
}

#[test]
fn complete_alternating_round_converges_on_winner_and_line() {
    let (mut red, mut yellow) = active_pair();

    for (sequence, column) in [0, 0, 1, 1, 2, 2, 3].into_iter().enumerate() {
        if sequence % 2 == 0 {
            exchange_turn(
                &mut red,
                RED_IDENTITY,
                &mut yellow,
                YELLOW_IDENTITY,
                column,
                sequence + 10,
            );
        } else {
            exchange_turn(
                &mut yellow,
                YELLOW_IDENTITY,
                &mut red,
                RED_IDENTITY,
                column,
                sequence + 10,
            );
        }
    }

    assert_eq!(red.game(), yellow.game());
    assert_eq!(red.state_digest(), yellow.state_digest());
    assert!(matches!(
        red.game().round().result(),
        fourcon::domain::RoundResult::Won {
            winner: Player::Red,
            ..
        }
    ));
}
