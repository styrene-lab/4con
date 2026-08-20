use fourcon::network::protocol::{APPLICATION, DecodeError, Envelope, MessageBody, VERSION};

const GAME_ID: &str = "11111111111111111111111111111111";
const MESSAGE_ID: &str = "22222222222222222222222222222222";

#[test]
fn invitation_round_trips_through_lxmf_content() {
    let invitation = Envelope::invite(
        GAME_ID,
        MESSAGE_ID,
        "aabbccddeeff00112233445566778899",
        "33333333333333333333333333333333",
    );

    let encoded = invitation.encode().unwrap();
    let decoded = Envelope::decode(&encoded).unwrap().unwrap();

    assert_eq!(decoded, invitation);
    assert_eq!(decoded.application, APPLICATION);
    assert_eq!(decoded.version, VERSION);
    assert!(matches!(decoded.body, MessageBody::Invite { .. }));
}

#[test]
fn all_version_one_bodies_round_trip() {
    let messages = [
        Envelope::accept(
            GAME_ID,
            MESSAGE_ID,
            "aabbccddeeff00112233445566778899",
            "33333333333333333333333333333333",
        ),
        Envelope::turn(GAME_ID, MESSAGE_ID, 0, 3, 4, "before-digest"),
        Envelope::acknowledgement(GAME_ID, MESSAGE_ID, 0, 3, "after-digest"),
        Envelope::sync_request(GAME_ID, MESSAGE_ID, 0, 4, "local-digest"),
        Envelope::sync_state(GAME_ID, MESSAGE_ID, 0, vec![0, 1, 0, 1], "state-digest"),
    ];

    for message in messages {
        let encoded = message.encode().unwrap();
        assert_eq!(Envelope::decode(&encoded).unwrap(), Some(message));
    }
}

#[test]
fn ordinary_lxmf_content_is_not_a_game_message() {
    assert_eq!(Envelope::decode("meet me at the library").unwrap(), None);
    assert_eq!(
        Envelope::decode(r#"{"application":"another.app","version":1}"#).unwrap(),
        None
    );
}

#[test]
fn malformed_game_content_and_unsupported_versions_are_distinct() {
    let malformed = format!(r#"{{"application":"{APPLICATION}","version":1"#);
    assert_eq!(Envelope::decode(&malformed), Err(DecodeError::Malformed));

    let unsupported = format!(
        r#"{{"application":"{APPLICATION}","version":99,"game_id":"{GAME_ID}","message_id":"{MESSAGE_ID}","body":{{"type":"sync_request","round":0,"next_ply":0,"digest":"x"}}}}"#
    );
    assert_eq!(
        Envelope::decode(&unsupported),
        Err(DecodeError::UnsupportedVersion(99))
    );
}
