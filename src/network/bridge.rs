use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};

use styrene_ipc::traits::Daemon;
use styrene_ipc::types::{DaemonEvent, SendChatRequest};
use tokio::sync::mpsc as tokio_mpsc;

use super::protocol::{DecodeError, Envelope};
use super::session::{InboundMessage, OutboundMessage};

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum BridgeEvent {
    Inbound(InboundMessage),
    Sent {
        protocol_message_id: String,
        lxmf_message_id: String,
    },
    DecodeRejected(DecodeError),
    Failed(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SubmitError {
    Full,
    Closed,
}

enum BridgeCommand {
    Send(OutboundMessage),
    Shutdown,
}

pub struct StyreneBridge {
    commands: Option<tokio_mpsc::Sender<BridgeCommand>>,
    events: mpsc::Receiver<BridgeEvent>,
    worker: Option<JoinHandle<()>>,
}

impl StyreneBridge {
    pub fn spawn(daemon: Arc<dyn Daemon>, capacity: usize) -> Result<Self, std::io::Error> {
        let (command_sender, command_receiver) = tokio_mpsc::channel(capacity);
        let (event_sender, event_receiver) = mpsc::sync_channel(capacity);
        let worker = thread::Builder::new()
            .name("4con-lxmf".into())
            .spawn(move || run_worker(daemon, command_receiver, event_sender))?;
        Ok(Self {
            commands: Some(command_sender),
            events: event_receiver,
            worker: Some(worker),
        })
    }

    pub fn submit(&self, message: OutboundMessage) -> Result<(), SubmitError> {
        self.commands
            .as_ref()
            .ok_or(SubmitError::Closed)?
            .try_send(BridgeCommand::Send(message))
            .map_err(|error| match error {
                tokio_mpsc::error::TrySendError::Full(_) => SubmitError::Full,
                tokio_mpsc::error::TrySendError::Closed(_) => SubmitError::Closed,
            })
    }

    pub fn try_receive(&self) -> Result<BridgeEvent, mpsc::TryRecvError> {
        self.events.try_recv()
    }
}

impl Drop for StyreneBridge {
    fn drop(&mut self) {
        if let Some(commands) = self.commands.take() {
            let _ = commands.try_send(BridgeCommand::Shutdown);
        }
        // Joining could block Bevy on path resolution; dropping detaches the worker.
        self.worker.take();
    }
}

fn run_worker(
    daemon: Arc<dyn Daemon>,
    commands: tokio_mpsc::Receiver<BridgeCommand>,
    events: mpsc::SyncSender<BridgeEvent>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = events.send(BridgeEvent::Failed(error.to_string()));
            return;
        }
    };
    runtime.block_on(worker_loop(daemon, commands, events));
}

async fn worker_loop(
    daemon: Arc<dyn Daemon>,
    mut commands: tokio_mpsc::Receiver<BridgeCommand>,
    events: mpsc::SyncSender<BridgeEvent>,
) {
    let mut inbound = match daemon.subscribe_messages(&[]).await {
        Ok(receiver) => receiver,
        Err(error) => {
            let _ = events.send(BridgeEvent::Failed(error.to_string()));
            return;
        }
    };

    loop {
        tokio::select! {
            command = commands.recv() => match command {
                Some(BridgeCommand::Send(message)) => {
                    let protocol_message_id = message.envelope.message_id.clone();
                    let content = match message.envelope.encode() {
                        Ok(content) => content,
                        Err(error) => {
                            let _ = events.send(BridgeEvent::Failed(error.to_string()));
                            continue;
                        }
                    };
                    let mut request = SendChatRequest::default();
                    request.peer_hash = message.destination;
                    request.content = content;
                    request.title = Some("4con/v1".into());
                    match daemon.send_chat(request).await {
                        Ok(lxmf_message_id) => {
                            let _ = events.send(BridgeEvent::Sent {
                                protocol_message_id,
                                lxmf_message_id,
                            });
                        }
                        Err(error) => {
                            let _ = events.send(BridgeEvent::Failed(error.to_string()));
                        }
                    }
                }
                Some(BridgeCommand::Shutdown) | None => break,
            },
            event = inbound.recv() => match event {
                Ok(DaemonEvent::Message { message, .. }) if !message.is_outgoing => {
                    match Envelope::decode(&message.content) {
                        Ok(Some(envelope)) => {
                            let _ = events.send(BridgeEvent::Inbound(InboundMessage::new(
                                message.source_hash,
                                envelope,
                            )));
                        }
                        Ok(None) => {}
                        Err(error) => {
                            let _ = events.send(BridgeEvent::DecodeRejected(error));
                        }
                    }
                }
                Ok(_) => {}
                Err(tokio::sync::broadcast::error::RecvError::Lagged(count)) => {
                    let _ = events.send(BridgeEvent::Failed(format!(
                        "inbound LXMF event stream lagged by {count} messages"
                    )));
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_command_queue_reports_backpressure() {
        let (sender, _receiver) = tokio_mpsc::channel(1);
        let message = OutboundMessage {
            destination: "peer".into(),
            envelope: Envelope::sync_request("game", "one", 0, 0, "digest"),
        };

        sender
            .try_send(BridgeCommand::Send(message.clone()))
            .unwrap();
        let error = sender.try_send(BridgeCommand::Send(message)).unwrap_err();

        assert!(matches!(error, tokio_mpsc::error::TrySendError::Full(_)));
    }
}
