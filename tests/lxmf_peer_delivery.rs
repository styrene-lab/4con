use std::sync::Arc;
use std::time::Duration;

use fourcon::network::bridge::{BridgeEvent, StyreneBridge};
use fourcon::network::protocol::{Envelope, MessageBody};
use fourcon::network::session::OutboundMessage;
use styrene_e2e::helpers::{
    await_inbound_count, await_inbound_message, two_connected_nodes, with_timeout,
};
use styrened::daemon_facade::DaemonFacade;

const GAME_ID: &str = "11111111111111111111111111111111";
const MESSAGE_ID: &str = "22222222222222222222222222222222";
const NONCE: &str = "33333333333333333333333333333333";

#[tokio::test]
async fn two_styrene_nodes_deliver_a_game_invitation_with_source_attribution() {
    with_timeout(async {
        let (alice, bob) = two_connected_nodes("4con-alice", "4con-bob").await;
        let invitation = Envelope::invite(GAME_ID, MESSAGE_ID, &alice.delivery_hash, NONCE);
        let content = invitation.encode().unwrap();

        alice
            .send_chat(&bob.delivery_hash, &content)
            .await
            .expect("send game invitation over LXMF");
        let received = await_inbound_message(&bob.app_context, Duration::from_secs(15)).await;
        let decoded = Envelope::decode(&received.content).unwrap().unwrap();

        assert_eq!(received.source, alice.identity_hash);
        assert_eq!(decoded, invitation);
        assert!(matches!(decoded.body, MessageBody::Invite { .. }));
    })
    .await;
}

#[tokio::test]
async fn complete_round_envelopes_survive_bidirectional_lxmf_delivery() {
    with_timeout(async {
        let (red, yellow) = two_connected_nodes("4con-red", "4con-yellow").await;
        let mut red_inbound = 0;
        let mut yellow_inbound = 0;

        for (ply, column) in [0_u8, 0, 1, 1, 2, 2, 3].into_iter().enumerate() {
            let (sender, receiver, expected_count) = if ply % 2 == 0 {
                yellow_inbound += 1;
                (&red, &yellow, yellow_inbound)
            } else {
                red_inbound += 1;
                (&yellow, &red, red_inbound)
            };
            let envelope = Envelope::turn(
                GAME_ID,
                format!("{:032x}", ply + 10),
                0,
                ply as u8,
                column,
                format!("digest-{ply}"),
            );
            sender
                .send_chat(&receiver.delivery_hash, &envelope.encode().unwrap())
                .await
                .expect("send turn over LXMF");
            let received = await_inbound_count(
                &receiver.app_context,
                expected_count,
                Duration::from_secs(15),
            )
            .await
            .into_iter()
            .find(|message| {
                Envelope::decode(&message.content).ok().flatten().as_ref() == Some(&envelope)
            })
            .expect("new turn envelope in receiver store");

            assert_eq!(received.source, sender.identity_hash);
            assert_eq!(Envelope::decode(&received.content).unwrap(), Some(envelope));
        }
    })
    .await;
}

#[tokio::test]
async fn daemon_bridge_converts_inbound_lxmf_event_without_blocking_bevy() {
    with_timeout(async {
        let (alice, bob) = two_connected_nodes("4con-bridge-alice", "4con-bridge-bob").await;
        let daemon = Arc::new(DaemonFacade::new(
            bob.app_context.clone(),
            bob.identity_hash.clone(),
        ));
        let bridge = StyreneBridge::spawn(daemon, 8).expect("start bridge worker");
        tokio::time::sleep(Duration::from_millis(100)).await;
        let invitation = Envelope::invite(GAME_ID, MESSAGE_ID, &alice.delivery_hash, NONCE);

        alice
            .send_chat(&bob.delivery_hash, &invitation.encode().unwrap())
            .await
            .expect("send bridged invitation");

        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        loop {
            match bridge.try_receive() {
                Ok(BridgeEvent::Inbound(inbound)) => {
                    assert_eq!(inbound.source_identity, alice.identity_hash);
                    assert_eq!(inbound.envelope, invitation);
                    break;
                }
                Ok(BridgeEvent::Failed(error)) => panic!("bridge failed: {error}"),
                Ok(_) | Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    panic!("bridge worker disconnected")
                }
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for bridge event"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await;
}

#[tokio::test]
async fn daemon_bridge_submits_outbound_lxmf_without_waiting_for_delivery() {
    with_timeout(async {
        let (alice, bob) = two_connected_nodes("4con-outbound-alice", "4con-outbound-bob").await;
        let daemon = Arc::new(DaemonFacade::new(
            alice.app_context.clone(),
            alice.identity_hash.clone(),
        ));
        let bridge = StyreneBridge::spawn(daemon, 8).expect("start bridge worker");
        tokio::time::sleep(Duration::from_millis(100)).await;
        let invitation = Envelope::invite(GAME_ID, MESSAGE_ID, &alice.delivery_hash, NONCE);

        bridge
            .submit(OutboundMessage {
                destination: bob.delivery_hash.clone(),
                envelope: invitation.clone(),
            })
            .expect("queue outbound invitation");

        let received = await_inbound_message(&bob.app_context, Duration::from_secs(15)).await;
        assert_eq!(
            Envelope::decode(&received.content).unwrap(),
            Some(invitation)
        );

        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            match bridge.try_receive() {
                Ok(BridgeEvent::Sent {
                    protocol_message_id,
                    lxmf_message_id,
                }) => {
                    assert_eq!(protocol_message_id, MESSAGE_ID);
                    assert!(!lxmf_message_id.is_empty());
                    break;
                }
                Ok(BridgeEvent::Failed(error)) => panic!("bridge failed: {error}"),
                Ok(_) | Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    panic!("bridge worker disconnected")
                }
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "timed out waiting for sent event"
            );
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await;
}
