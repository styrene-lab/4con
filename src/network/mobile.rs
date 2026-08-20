use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::{Deserialize, Serialize};
use styrene_ipc::traits::{Daemon, DaemonIdentity};
use styrened::mobile::{IdentityBackend, MobileConfig, MobileInterfaceConfig, MobileNode};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

use super::session::PeerAddress;

const TICKET_PREFIX: &str = "4con1:";

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DirectConnectTicket {
    pub tcp_address: SocketAddr,
    pub delivery_hash: String,
}

impl DirectConnectTicket {
    pub fn new(
        tcp_address: SocketAddr,
        delivery_hash: impl Into<String>,
    ) -> Result<Self, TicketError> {
        if tcp_address.ip().is_unspecified() {
            return Err(TicketError::WildcardAddress);
        }
        if tcp_address.port() == 0 {
            return Err(TicketError::InvalidAddress);
        }
        let delivery_hash = delivery_hash.into();
        let decoded = hex::decode(&delivery_hash).map_err(|_| TicketError::InvalidDeliveryHash)?;
        if decoded.len() != 16 || delivery_hash.len() != 32 {
            return Err(TicketError::InvalidDeliveryHash);
        }
        Ok(Self {
            tcp_address,
            delivery_hash: delivery_hash.to_ascii_lowercase(),
        })
    }

    pub fn encode(&self) -> String {
        let payload = TicketPayload {
            version: 1,
            tcp_address: self.tcp_address.to_string(),
            delivery_hash: self.delivery_hash.clone(),
        };
        let json = serde_json::to_vec(&payload).expect("direct ticket payload is serializable");
        format!("{TICKET_PREFIX}{}", URL_SAFE_NO_PAD.encode(json))
    }

    pub fn decode(value: &str) -> Result<Self, TicketError> {
        let encoded = value
            .trim()
            .strip_prefix(TICKET_PREFIX)
            .ok_or(TicketError::InvalidPrefix)?;
        let bytes = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| TicketError::InvalidEncoding)?;
        let payload: TicketPayload =
            serde_json::from_slice(&bytes).map_err(|_| TicketError::InvalidPayload)?;
        if payload.version != 1 {
            return Err(TicketError::UnsupportedVersion(payload.version));
        }
        let address = payload
            .tcp_address
            .parse()
            .map_err(|_| TicketError::InvalidAddress)?;
        Self::new(address, payload.delivery_hash)
    }
}

#[derive(Debug, Eq, PartialEq, thiserror::Error)]
pub enum TicketError {
    #[error("invalid direct connection ticket prefix")]
    InvalidPrefix,
    #[error("invalid direct connection ticket encoding")]
    InvalidEncoding,
    #[error("invalid direct connection ticket payload")]
    InvalidPayload,
    #[error("unsupported direct connection ticket version {0}")]
    UnsupportedVersion(u8),
    #[error("invalid direct TCP address")]
    InvalidAddress,
    #[error("wildcard TCP address cannot be advertised")]
    WildcardAddress,
    #[error("invalid LXMF delivery hash")]
    InvalidDeliveryHash,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketPayload {
    version: u8,
    tcp_address: String,
    delivery_hash: String,
}

#[derive(Clone, Debug)]
pub struct DirectMobileConfig {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub display_name: Option<String>,
    pub identity_backend: IdentityBackend,
    pub mode: DirectMobileMode,
}

impl DirectMobileConfig {
    pub fn host(
        config_dir: PathBuf,
        data_dir: PathBuf,
        bind_address: SocketAddr,
        advertised_address: Option<SocketAddr>,
        display_name: Option<String>,
    ) -> Self {
        Self {
            config_dir,
            data_dir,
            display_name,
            identity_backend: IdentityBackend::Keychain,
            mode: DirectMobileMode::Host {
                bind_address,
                advertised_address,
            },
        }
    }

    pub fn join(
        config_dir: PathBuf,
        data_dir: PathBuf,
        ticket: DirectConnectTicket,
        display_name: Option<String>,
    ) -> Self {
        Self {
            config_dir,
            data_dir,
            display_name,
            identity_backend: IdentityBackend::Keychain,
            mode: DirectMobileMode::Join { ticket },
        }
    }
}

#[derive(Clone, Debug)]
pub enum DirectMobileMode {
    Host {
        bind_address: SocketAddr,
        advertised_address: Option<SocketAddr>,
    },
    Join {
        ticket: DirectConnectTicket,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DirectLaunchOptions {
    Local,
    Host {
        bind_address: SocketAddr,
        advertised_address: Option<SocketAddr>,
        storage_root: PathBuf,
        display_name: Option<String>,
    },
    Join {
        ticket: DirectConnectTicket,
        storage_root: PathBuf,
        display_name: Option<String>,
    },
}

impl DirectLaunchOptions {
    pub fn parse<I, S>(arguments: I) -> Result<Self, LaunchError>
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        let mut arguments = arguments.into_iter().map(Into::into);
        let mut host = None;
        let mut join = None;
        let mut advertised_address = None;
        let mut storage_root = PathBuf::from(".4con");
        let mut display_name = None;

        while let Some(argument) = arguments.next() {
            let value = match argument.as_str() {
                "--host" | "--join" | "--advertise" | "--storage-root" | "--name" => arguments
                    .next()
                    .ok_or_else(|| LaunchError::MissingValue(argument.clone()))?,
                _ => return Err(LaunchError::UnknownOption(argument)),
            };
            match argument.as_str() {
                "--host" => {
                    host = Some(
                        value
                            .parse()
                            .map_err(|_| LaunchError::InvalidAddress(value))?,
                    );
                }
                "--join" => join = Some(DirectConnectTicket::decode(&value)?),
                "--advertise" => {
                    advertised_address = Some(
                        value
                            .parse()
                            .map_err(|_| LaunchError::InvalidAddress(value))?,
                    );
                }
                "--storage-root" => storage_root = PathBuf::from(value),
                "--name" => display_name = Some(value),
                _ => unreachable!(),
            }
        }

        match (host, join) {
            (Some(_), Some(_)) => Err(LaunchError::ConflictingModes),
            (None, Some(_)) if advertised_address.is_some() => {
                Err(LaunchError::AdvertiseWithoutHost)
            }
            (Some(bind_address), None) => Ok(Self::Host {
                bind_address,
                advertised_address,
                storage_root,
                display_name,
            }),
            (None, Some(ticket)) => Ok(Self::Join {
                ticket,
                storage_root,
                display_name,
            }),
            (None, None) if advertised_address.is_some() => Err(LaunchError::AdvertiseWithoutHost),
            (None, None) => Ok(Self::Local),
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("missing value for {0}")]
    MissingValue(String),
    #[error("unknown launch option {0}")]
    UnknownOption(String),
    #[error("--host and --join are mutually exclusive")]
    ConflictingModes,
    #[error("invalid socket address {0}")]
    InvalidAddress(String),
    #[error("--advertise requires --host")]
    AdvertiseWithoutHost,
    #[error(transparent)]
    Ticket(#[from] TicketError),
}

pub struct DirectMobileNode {
    node: Option<MobileNode>,
    runtime: Option<Runtime>,
    announce_task: Option<JoinHandle<()>>,
    local_peer: PeerAddress,
    ticket: Option<DirectConnectTicket>,
}

impl std::fmt::Debug for DirectMobileNode {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("DirectMobileNode")
            .field("local_peer", &self.local_peer)
            .field("ticket", &self.ticket)
            .finish_non_exhaustive()
    }
}

impl DirectMobileNode {
    pub fn boot(config: DirectMobileConfig) -> Result<Self, DirectMobileError> {
        if matches!(
            &config.mode,
            DirectMobileMode::Host {
                bind_address,
                advertised_address: None,
            } if bind_address.ip().is_unspecified()
        ) {
            return Err(DirectMobileError::WildcardHostWithoutAdvertisement);
        }

        let interfaces = match &config.mode {
            DirectMobileMode::Host { bind_address, .. } => vec![MobileInterfaceConfig::TcpServer {
                bind_address: bind_address.to_string(),
            }],
            DirectMobileMode::Join { ticket } => vec![MobileInterfaceConfig::TcpClient {
                remote_address: ticket.tcp_address.to_string(),
            }],
        };
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|error| DirectMobileError::Boot(error.to_string()))?;
        let node = runtime
            .block_on(MobileNode::boot(MobileConfig {
                config_dir: config.config_dir,
                data_dir: config.data_dir,
                hub_address: None,
                hub_delivery_hash: None,
                display_name: config.display_name,
                identity_backend: config.identity_backend,
                interfaces,
            }))
            .map_err(|error| DirectMobileError::Boot(error.to_string()))?;
        let delivery_hash = node.delivery_hash().ok_or_else(|| {
            DirectMobileError::Boot("mobile node has no delivery destination".into())
        })?;
        let local_peer = PeerAddress::new(
            node.app_context.identity().identity_hash(),
            delivery_hash.clone(),
        );
        let ticket = match &config.mode {
            DirectMobileMode::Host {
                advertised_address, ..
            } => {
                let bound = *node.tcp_listen_addresses().first().ok_or_else(|| {
                    DirectMobileError::Boot("mobile host has no TCP listener".into())
                })?;
                let mut advertised = advertised_address.unwrap_or(bound);
                if advertised.port() == 0 {
                    advertised.set_port(bound.port());
                }
                Some(DirectConnectTicket::new(advertised, delivery_hash)?)
            }
            DirectMobileMode::Join { .. } => None,
        };
        let facade = node.facade.clone();
        let announce_task = runtime.spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(2));
            loop {
                interval.tick().await;
                let _ = DaemonIdentity::announce(facade.as_ref()).await;
            }
        });

        Ok(Self {
            node: Some(node),
            runtime: Some(runtime),
            announce_task: Some(announce_task),
            local_peer,
            ticket,
        })
    }

    pub fn local_peer(&self) -> PeerAddress {
        self.local_peer.clone()
    }

    pub fn ticket(&self) -> Option<DirectConnectTicket> {
        self.ticket.clone()
    }

    pub fn daemon(&self) -> Arc<dyn Daemon> {
        self.node
            .as_ref()
            .expect("direct mobile node is active")
            .facade
            .clone()
    }

    pub fn shutdown(&mut self) -> Result<(), DirectMobileError> {
        if let Some(task) = self.announce_task.take() {
            task.abort();
        }
        if let (Some(node), Some(runtime)) = (self.node.take(), self.runtime.as_ref()) {
            runtime
                .block_on(node.shutdown())
                .map_err(|error| DirectMobileError::Shutdown(error.to_string()))?;
        }
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_secs(2));
        }
        Ok(())
    }
}

impl Drop for DirectMobileNode {
    fn drop(&mut self) {
        if let Some(task) = self.announce_task.take() {
            task.abort();
        }
        self.node.take();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_millis(100));
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum DirectMobileError {
    #[error("wildcard host bind requires an advertised address")]
    WildcardHostWithoutAdvertisement,
    #[error("direct mobile boot failed: {0}")]
    Boot(String),
    #[error("direct mobile shutdown failed: {0}")]
    Shutdown(String),
    #[error(transparent)]
    Ticket(#[from] TicketError),
}
