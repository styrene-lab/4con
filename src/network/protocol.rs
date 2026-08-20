use serde::{Deserialize, Serialize};

pub const APPLICATION: &str = "io.styrene.4con";
pub const VERSION: u16 = 1;

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub application: String,
    pub version: u16,
    pub game_id: String,
    pub message_id: String,
    pub body: MessageBody,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MessageBody {
    Invite {
        red_delivery: String,
        nonce: String,
    },
    Accept {
        yellow_delivery: String,
        nonce: String,
    },
    Turn {
        round: u32,
        ply: u8,
        column: u8,
        before_digest: String,
    },
    Acknowledgement {
        round: u32,
        ply: u8,
        after_digest: String,
    },
    SyncRequest {
        round: u32,
        next_ply: u8,
        digest: String,
    },
    SyncState {
        round: u32,
        columns: Vec<u8>,
        digest: String,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DecodeError {
    Malformed,
    UnsupportedVersion(u16),
}

impl Envelope {
    pub fn invite(
        game_id: impl Into<String>,
        message_id: impl Into<String>,
        red_delivery: impl Into<String>,
        nonce: impl Into<String>,
    ) -> Self {
        Self::new(
            game_id,
            message_id,
            MessageBody::Invite {
                red_delivery: red_delivery.into(),
                nonce: nonce.into(),
            },
        )
    }

    pub fn accept(
        game_id: impl Into<String>,
        message_id: impl Into<String>,
        yellow_delivery: impl Into<String>,
        nonce: impl Into<String>,
    ) -> Self {
        Self::new(
            game_id,
            message_id,
            MessageBody::Accept {
                yellow_delivery: yellow_delivery.into(),
                nonce: nonce.into(),
            },
        )
    }

    pub fn turn(
        game_id: impl Into<String>,
        message_id: impl Into<String>,
        round: u32,
        ply: u8,
        column: u8,
        before_digest: impl Into<String>,
    ) -> Self {
        Self::new(
            game_id,
            message_id,
            MessageBody::Turn {
                round,
                ply,
                column,
                before_digest: before_digest.into(),
            },
        )
    }

    pub fn acknowledgement(
        game_id: impl Into<String>,
        message_id: impl Into<String>,
        round: u32,
        ply: u8,
        after_digest: impl Into<String>,
    ) -> Self {
        Self::new(
            game_id,
            message_id,
            MessageBody::Acknowledgement {
                round,
                ply,
                after_digest: after_digest.into(),
            },
        )
    }

    pub fn sync_request(
        game_id: impl Into<String>,
        message_id: impl Into<String>,
        round: u32,
        next_ply: u8,
        digest: impl Into<String>,
    ) -> Self {
        Self::new(
            game_id,
            message_id,
            MessageBody::SyncRequest {
                round,
                next_ply,
                digest: digest.into(),
            },
        )
    }

    pub fn sync_state(
        game_id: impl Into<String>,
        message_id: impl Into<String>,
        round: u32,
        columns: Vec<u8>,
        digest: impl Into<String>,
    ) -> Self {
        Self::new(
            game_id,
            message_id,
            MessageBody::SyncState {
                round,
                columns,
                digest: digest.into(),
            },
        )
    }

    fn new(game_id: impl Into<String>, message_id: impl Into<String>, body: MessageBody) -> Self {
        Self {
            application: APPLICATION.into(),
            version: VERSION,
            game_id: game_id.into(),
            message_id: message_id.into(),
            body,
        }
    }

    pub fn encode(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    pub fn decode(content: &str) -> Result<Option<Self>, DecodeError> {
        let value: serde_json::Value = match serde_json::from_str(content) {
            Ok(value) => value,
            Err(_) if content.contains(APPLICATION) => return Err(DecodeError::Malformed),
            Err(_) => return Ok(None),
        };
        let Some(application) = value.get("application").and_then(serde_json::Value::as_str) else {
            return Ok(None);
        };
        if application != APPLICATION {
            return Ok(None);
        }
        let version = value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .ok_or(DecodeError::Malformed)?;
        if version != u64::from(VERSION) {
            return Err(DecodeError::UnsupportedVersion(version as u16));
        }

        serde_json::from_value(value)
            .map(Some)
            .map_err(|_| DecodeError::Malformed)
    }
}
