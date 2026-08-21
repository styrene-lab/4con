use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use styrene_ipc::traits::Daemon;

use crate::ai::{Difficulty, choose_move};
use crate::domain::{COLUMNS, Coordinate, Match, PlacementError, Player, ROWS, RoundResult};
use crate::network::bridge::{BridgeEvent, StyreneBridge, SubmitError};
use crate::network::protocol::{Envelope, MessageBody};
use crate::network::session::{
    InboundMessage, PeerAddress, PeerSession, SessionEffect, SessionIds, SessionStatus,
};

const INK: Color = Color::srgb(0.93, 0.95, 0.98);
const MUTED: Color = Color::srgb(0.58, 0.64, 0.72);
const PANEL: Color = Color::srgb(0.065, 0.09, 0.14);
const BOARD_BLUE: Color = Color::srgb(0.055, 0.29, 0.58);
const BOARD_HOVER: Color = Color::srgba(0.2, 0.65, 1.0, 0.18);
const EMPTY_CELL: Color = Color::srgb(0.025, 0.045, 0.075);
const RED: Color = Color::srgb(0.96, 0.19, 0.22);
const YELLOW: Color = Color::srgb(1.0, 0.76, 0.08);
const RED_PREVIEW: Color = Color::srgb(0.38, 0.11, 0.14);
const YELLOW_PREVIEW: Color = Color::srgb(0.38, 0.3, 0.08);
const WIN_BORDER: Color = Color::srgb(0.95, 1.0, 0.72);
const BUTTON: Color = Color::srgb(0.12, 0.17, 0.25);
const BUTTON_HOVER: Color = Color::srgb(0.18, 0.27, 0.4);

pub struct FourconPlugin;

impl Plugin for FourconPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GameSession>()
            .init_resource::<InputState>()
            .init_resource::<SafeAreaInsets>()
            .init_resource::<PeerPlay>()
            .init_resource::<ComputerOpponent>()
            .add_systems(Startup, setup)
            .add_systems(
                Update,
                (
                    read_column_buttons,
                    read_keyboard,
                    read_action_buttons,
                    poll_peer_network,
                    apply_column_selection,
                    apply_computer_turn,
                    synchronize_ui,
                    apply_responsive_layout,
                )
                    .chain(),
            );
    }
}

#[derive(Resource, Default)]
struct GameSession {
    game: Match,
    feedback: String,
    confirm_reset: bool,
}

#[derive(Resource, Default)]
struct InputState {
    focused_column: usize,
    pending_column: Option<usize>,
}

#[derive(Resource)]
struct ComputerOpponent {
    enabled: bool,
    difficulty: Difficulty,
    variation: u64,
    think_timer: Timer,
    thinking: bool,
}

impl Default for ComputerOpponent {
    fn default() -> Self {
        Self {
            enabled: false,
            difficulty: Difficulty::default(),
            variation: 0,
            think_timer: Timer::from_seconds(0.35, TimerMode::Once),
            thinking: false,
        }
    }
}

impl ComputerOpponent {
    fn cancel_thinking(&mut self) {
        self.thinking = false;
        self.think_timer.reset();
    }
}

#[derive(Resource, Default)]
pub struct PeerPlay {
    local: Option<PeerAddress>,
    session: Option<PeerSession>,
    pending_invitation: Option<InboundMessage>,
    bridge: Option<Mutex<StyreneBridge>>,
    status: String,
    next_message: u64,
    deferred: VecDeque<crate::network::session::OutboundMessage>,
}

impl PeerPlay {
    pub fn attach(
        &mut self,
        local: PeerAddress,
        daemon: Arc<dyn Daemon>,
        queue_capacity: usize,
    ) -> Result<(), std::io::Error> {
        self.bridge = Some(Mutex::new(StyreneBridge::spawn(daemon, queue_capacity)?));
        self.local = Some(local);
        self.status = "LXMF ready".into();
        Ok(())
    }

    pub fn host(
        &mut self,
        remote_delivery: impl Into<String>,
        ids: SessionIds,
    ) -> Result<Envelope, PeerPlayError> {
        let local = self.local.clone().ok_or(PeerPlayError::NotAttached)?;
        let (session, invitation) = PeerSession::host(local, remote_delivery, ids);
        self.submit(&invitation)?;
        self.status = "Invitation sent; waiting for peer".into();
        self.session = Some(session);
        Ok(invitation.envelope)
    }

    pub fn pending_invitation(&self) -> Option<&Envelope> {
        self.pending_invitation
            .as_ref()
            .map(|message| &message.envelope)
    }

    pub fn accept_pending(&mut self) -> Result<Envelope, PeerPlayError> {
        let local = self.local.clone().ok_or(PeerPlayError::NotAttached)?;
        let invitation = self
            .pending_invitation
            .take()
            .ok_or(PeerPlayError::NoInvitation)?;
        let invitation_backup = invitation.clone();
        let acceptance_id = self.next_message_id();
        let (session, acceptance) =
            PeerSession::accept_invitation(local, invitation, acceptance_id)
                .map_err(|error| PeerPlayError::Session(format!("{error:?}")))?;
        if let Err(error) = self.submit(&acceptance) {
            self.pending_invitation = Some(invitation_backup);
            return Err(error);
        }
        self.status = "Connected; Red to move".into();
        self.session = Some(session);
        Ok(acceptance.envelope)
    }

    pub fn status(&self) -> &str {
        if self.bridge.is_none() {
            "Local play"
        } else {
            &self.status
        }
    }

    pub fn set_status(&mut self, status: impl Into<String>) {
        self.status = status.into();
    }

    pub fn session(&self) -> Option<&PeerSession> {
        self.session.as_ref()
    }

    fn submit_effects(&mut self, effects: Vec<SessionEffect>) -> Result<bool, PeerPlayError> {
        let mut all_queued = self.deferred.is_empty();
        for effect in effects {
            match effect {
                SessionEffect::Send(message) if !self.deferred.is_empty() => {
                    self.deferred.push_back(message);
                    all_queued = false;
                }
                SessionEffect::Send(message) => match self.submit(&message) {
                    Ok(()) => {}
                    Err(PeerPlayError::Backpressure(SubmitError::Full)) => {
                        self.deferred.push_back(message);
                        self.status = "LXMF queue busy; message retained for retry".into();
                        all_queued = false;
                    }
                    Err(error) => return Err(error),
                },
                SessionEffect::TurnAcknowledged { .. } => {
                    self.status = "Move acknowledged; waiting for peer".into();
                }
                SessionEffect::TurnApplied { .. } => {
                    self.status = "Peer moved; your turn".into();
                }
                SessionEffect::Buffered { .. } => {
                    self.status = "Received an early turn; waiting for sequence".into();
                }
                SessionEffect::Duplicate { .. } => {}
                SessionEffect::Rejected(error) => {
                    self.status = format!("Buffered peer turn rejected: {error:?}");
                }
            }
        }
        Ok(all_queued)
    }

    fn flush_deferred(&mut self) -> Result<(), PeerPlayError> {
        while let Some(message) = self.deferred.pop_front() {
            match self.submit(&message) {
                Ok(()) => self.status = "Queued LXMF message resumed".into(),
                Err(PeerPlayError::Backpressure(SubmitError::Full)) => {
                    self.deferred.push_front(message);
                    break;
                }
                Err(error) => {
                    self.deferred.push_front(message);
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    fn submit(
        &self,
        message: &crate::network::session::OutboundMessage,
    ) -> Result<(), PeerPlayError> {
        let bridge = self.bridge.as_ref().ok_or(PeerPlayError::NotAttached)?;
        bridge
            .lock()
            .map_err(|_| PeerPlayError::BridgeClosed)?
            .submit(message.clone())
            .map_err(PeerPlayError::Backpressure)
    }

    fn next_message_id(&mut self) -> String {
        self.next_message += 1;
        format!("{:032x}", self.next_message)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PeerPlayError {
    NotAttached,
    NoInvitation,
    BridgeClosed,
    Backpressure(SubmitError),
    Session(String),
}

impl InputState {
    fn queue(&mut self, column: usize) {
        if self.pending_column.is_none() {
            self.pending_column = Some(column);
        }
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct SafeAreaInsets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayoutMetrics {
    pub portrait: bool,
    pub board_width: f32,
    pub board_height: f32,
    pub outer_gap: f32,
}

impl LayoutMetrics {
    pub fn calculate(width: f32, height: f32, safe: SafeAreaInsets) -> Self {
        let usable_width = (width - safe.left - safe.right).max(0.0);
        let usable_height = (height - safe.top - safe.bottom).max(0.0);
        let portrait = usable_height >= usable_width * 0.9;
        let outer_gap = if usable_width < 480.0 { 12.0 } else { 20.0 };
        let (width_budget, height_budget) = if portrait {
            (usable_width - outer_gap * 2.0, usable_height - 250.0)
        } else {
            (usable_width * 0.64, usable_height - 180.0)
        };
        let board_width = width_budget
            .min(height_budget * COLUMNS as f32 / ROWS as f32)
            .max(140.0);

        Self {
            portrait,
            board_width,
            board_height: board_width * ROWS as f32 / COLUMNS as f32,
            outer_gap,
        }
    }
}

#[derive(Component)]
struct AppRoot;

#[derive(Component)]
struct Content;

#[derive(Component)]
struct Board;

#[derive(Component)]
struct ColumnButton(usize);

#[derive(Component)]
struct Cell(Coordinate);

#[derive(Component)]
struct TurnText;

#[derive(Component)]
struct ScoreText(Player);

#[derive(Component)]
struct ResultText;

#[derive(Component)]
struct NetworkText;

#[derive(Component)]
struct ConfirmPanel;

#[derive(Component)]
struct AcceptPeerButton;

#[derive(Component, Clone, Copy)]
enum SessionAction {
    NewRound,
    RequestReset,
    AcceptPeer,
    ComputerDecrease,
    ComputerToggle,
    ComputerIncrease,
    ConfirmReset,
    CancelReset,
}

type ScoreQuery<'w, 's> = Query<
    'w,
    's,
    (&'static ScoreText, &'static mut Text),
    (Without<TurnText>, Without<ResultText>, Without<NetworkText>),
>;
type RootNode<'w, 's> =
    Single<'w, 's, &'static mut Node, (With<AppRoot>, Without<Content>, Without<Board>)>;
type ContentNode<'w, 's> =
    Single<'w, 's, &'static mut Node, (With<Content>, Without<AppRoot>, Without<Board>)>;
type BoardNode<'w, 's> =
    Single<'w, 's, &'static mut Node, (With<Board>, Without<AppRoot>, Without<Content>)>;
type TurnTextNode<'w, 's> =
    Single<'w, 's, &'static mut Text, (With<TurnText>, Without<ResultText>, Without<NetworkText>)>;
type ResultTextNode<'w, 's> =
    Single<'w, 's, &'static mut Text, (With<ResultText>, Without<TurnText>, Without<NetworkText>)>;
type NetworkTextNode<'w, 's> =
    Single<'w, 's, &'static mut Text, (With<NetworkText>, Without<TurnText>, Without<ResultText>)>;

#[derive(SystemParam)]
struct UiBindings<'w, 's> {
    cells: Query<
        'w,
        's,
        (
            &'static Cell,
            &'static mut BackgroundColor,
            &'static mut BorderColor,
        ),
        Without<ColumnButton>,
    >,
    columns: Query<
        'w,
        's,
        (
            &'static ColumnButton,
            &'static Interaction,
            &'static mut BackgroundColor,
        ),
        Without<Cell>,
    >,
    turn: TurnTextNode<'w, 's>,
    result: ResultTextNode<'w, 's>,
    network: NetworkTextNode<'w, 's>,
    scores: ScoreQuery<'w, 's>,
    confirm_panel:
        Single<'w, 's, &'static mut Node, (With<ConfirmPanel>, Without<AcceptPeerButton>)>,
    accept_peer: Single<'w, 's, &'static mut Node, (With<AcceptPeerButton>, Without<ConfirmPanel>)>,
}

#[derive(SystemParam)]
struct LayoutNodes<'w, 's> {
    root: RootNode<'w, 's>,
    content: ContentNode<'w, 's>,
    board: BoardNode<'w, 's>,
}

fn setup(mut commands: Commands) {
    commands.spawn(Camera2d);
    commands
        .spawn((
            AppRoot,
            Node {
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.025, 0.035, 0.055)),
        ))
        .with_children(|root| {
            root.spawn((
                Content,
                Node {
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    row_gap: px(14),
                    ..default()
                },
            ))
            .with_children(|content| {
                content
                    .spawn(Node {
                        width: percent(100),
                        align_items: AlignItems::Center,
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: px(16),
                        ..default()
                    })
                    .with_children(|header| {
                        spawn_score(header, Player::Red);
                        header.spawn((
                            TurnText,
                            Text::new("RED TO MOVE"),
                            TextFont {
                                font_size: FontSize::Px(22.0),
                                ..default()
                            },
                            TextColor(INK),
                            TextLayout::justify(Justify::Center),
                        ));
                        spawn_score(header, Player::Yellow);
                    });

                content
                    .spawn((
                        Board,
                        Node {
                            flex_direction: FlexDirection::Row,
                            padding: UiRect::all(px(5)),
                            border: UiRect::all(px(2)),
                            border_radius: BorderRadius::all(px(18)),
                            ..default()
                        },
                        BackgroundColor(BOARD_BLUE),
                        BorderColor::all(Color::srgb(0.15, 0.48, 0.82)),
                    ))
                    .with_children(|board| {
                        for column in 0..COLUMNS {
                            board
                                .spawn((
                                    ColumnButton(column),
                                    Button,
                                    Node {
                                        width: percent(100.0 / COLUMNS as f32),
                                        height: percent(100),
                                        flex_direction: FlexDirection::Column,
                                        padding: UiRect::all(px(2)),
                                        border_radius: BorderRadius::all(px(12)),
                                        ..default()
                                    },
                                    BackgroundColor(Color::NONE),
                                ))
                                .with_children(|column_node| {
                                    for row in (0..ROWS).rev() {
                                        column_node.spawn((
                                            Cell(Coordinate { column, row }),
                                            Node {
                                                width: percent(100),
                                                height: percent(100.0 / ROWS as f32),
                                                margin: UiRect::all(px(2)),
                                                border: UiRect::all(px(3)),
                                                border_radius: BorderRadius::all(percent(50)),
                                                ..default()
                                            },
                                            BackgroundColor(EMPTY_CELL),
                                            BorderColor::all(BOARD_BLUE),
                                        ));
                                    }
                                });
                        }
                    });

                content.spawn((
                    ResultText,
                    Text::new("Choose a column: tap, click, or press 1-7"),
                    TextFont {
                        font_size: FontSize::Px(17.0),
                        ..default()
                    },
                    TextColor(MUTED),
                    TextLayout::justify(Justify::Center),
                ));

                content.spawn((
                    NetworkText,
                    Text::new("LOCAL PLAY"),
                    TextFont {
                        font_size: FontSize::Px(12.0),
                        ..default()
                    },
                    TextColor(Color::srgb(0.34, 0.72, 0.9)),
                    TextLayout::justify(Justify::Center),
                ));

                content
                    .spawn(Node {
                        width: percent(100),
                        justify_content: JustifyContent::Center,
                        column_gap: px(10),
                        ..default()
                    })
                    .with_children(|actions| {
                        spawn_action_button(actions, SessionAction::NewRound, "NEW ROUND");
                        spawn_action_button(actions, SessionAction::RequestReset, "RESET MATCH");
                        spawn_action_button(actions, SessionAction::AcceptPeer, "ACCEPT PEER");
                    });

                content
                    .spawn(Node {
                        width: percent(100),
                        justify_content: JustifyContent::Center,
                        column_gap: px(8),
                        ..default()
                    })
                    .with_children(|actions| {
                        spawn_sized_action_button(
                            actions,
                            SessionAction::ComputerDecrease,
                            "-",
                            64.0,
                        );
                        spawn_sized_action_button(
                            actions,
                            SessionAction::ComputerToggle,
                            "VS CPU",
                            120.0,
                        );
                        spawn_sized_action_button(
                            actions,
                            SessionAction::ComputerIncrease,
                            "+",
                            64.0,
                        );
                    });
            });

            root.spawn((
                ConfirmPanel,
                Node {
                    display: Display::None,
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.01, 0.015, 0.025, 0.9)),
                ZIndex(10),
            ))
            .with_children(|overlay| {
                overlay
                    .spawn((
                        Node {
                            width: px(310),
                            padding: UiRect::all(px(24)),
                            flex_direction: FlexDirection::Column,
                            align_items: AlignItems::Center,
                            row_gap: px(18),
                            border: UiRect::all(px(2)),
                            border_radius: BorderRadius::all(px(18)),
                            ..default()
                        },
                        BackgroundColor(PANEL),
                        BorderColor::all(Color::srgb(0.2, 0.3, 0.44)),
                    ))
                    .with_children(|dialog| {
                        dialog.spawn((
                            Text::new(
                                "Reset this match?\nThe board and both scores will be cleared.",
                            ),
                            TextFont {
                                font_size: FontSize::Px(20.0),
                                ..default()
                            },
                            TextColor(INK),
                            TextLayout::justify(Justify::Center),
                        ));
                        dialog
                            .spawn(Node {
                                column_gap: px(10),
                                ..default()
                            })
                            .with_children(|actions| {
                                spawn_action_button(
                                    actions,
                                    SessionAction::CancelReset,
                                    "KEEP PLAYING",
                                );
                                spawn_action_button(actions, SessionAction::ConfirmReset, "RESET");
                            });
                    });
            });
        });
}

fn spawn_score(parent: &mut ChildSpawnerCommands, player: Player) {
    parent
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|score| {
            score.spawn((
                Text::new(player.to_string().to_uppercase()),
                TextFont {
                    font_size: FontSize::Px(12.0),
                    ..default()
                },
                TextColor(match player {
                    Player::Red => RED,
                    Player::Yellow => YELLOW,
                }),
            ));
            score.spawn((
                ScoreText(player),
                Text::new("0"),
                TextFont {
                    font_size: FontSize::Px(26.0),
                    ..default()
                },
                TextColor(INK),
            ));
        });
}

fn spawn_action_button(
    parent: &mut ChildSpawnerCommands,
    action: SessionAction,
    label: &'static str,
) {
    spawn_sized_action_button(parent, action, label, 120.0);
}

fn spawn_sized_action_button(
    parent: &mut ChildSpawnerCommands,
    action: SessionAction,
    label: &'static str,
    min_width: f32,
) {
    let mut button = parent.spawn((
        action,
        Button,
        Node {
            min_width: px(min_width),
            min_height: px(48),
            padding: UiRect::axes(px(14), px(10)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(12)),
            ..default()
        },
        BackgroundColor(BUTTON),
        BorderColor::all(Color::srgb(0.22, 0.3, 0.41)),
    ));
    if matches!(action, SessionAction::AcceptPeer) {
        button.insert(AcceptPeerButton);
    }
    button.with_child((
        Text::new(label),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(INK),
    ));
}

fn read_column_buttons(
    mut buttons: Query<(&Interaction, &ColumnButton, &mut BackgroundColor), Changed<Interaction>>,
    session: Res<GameSession>,
    computer: Res<ComputerOpponent>,
    peer: Res<PeerPlay>,
    mut input: ResMut<InputState>,
) {
    for (interaction, column, mut background) in &mut buttons {
        *background = match *interaction {
            Interaction::Pressed
                if !session.confirm_reset && !computer_owns_turn(&computer, &session, &peer) =>
            {
                input.focused_column = column.0;
                input.queue(column.0);
                BackgroundColor(BOARD_HOVER)
            }
            Interaction::Hovered if !session.confirm_reset => BackgroundColor(BOARD_HOVER),
            _ => BackgroundColor(Color::NONE),
        };
    }
}

fn read_keyboard(
    keys: Res<ButtonInput<KeyCode>>,
    session: Res<GameSession>,
    computer: Res<ComputerOpponent>,
    peer: Res<PeerPlay>,
    mut input: ResMut<InputState>,
) {
    if session.confirm_reset || computer_owns_turn(&computer, &session, &peer) {
        return;
    }

    if keys.just_pressed(KeyCode::ArrowLeft) {
        input.focused_column = input.focused_column.saturating_sub(1);
    }
    if keys.just_pressed(KeyCode::ArrowRight) {
        input.focused_column = (input.focused_column + 1).min(COLUMNS - 1);
    }

    let digit = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
    ]
    .into_iter()
    .position(|key| keys.just_pressed(key));
    let selected = digit.or_else(|| {
        (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::Space))
            .then_some(input.focused_column)
    });
    if let Some(column) = selected {
        input.queue(column);
    }
}

fn read_action_buttons(
    mut buttons: Query<(&Interaction, &SessionAction, &mut BackgroundColor), Changed<Interaction>>,
    mut session: ResMut<GameSession>,
    mut input: ResMut<InputState>,
    mut peer: ResMut<PeerPlay>,
    mut computer: ResMut<ComputerOpponent>,
) {
    for (interaction, action, mut background) in &mut buttons {
        *background = match *interaction {
            Interaction::Pressed => {
                if matches!(action, SessionAction::AcceptPeer) {
                    session.feedback = match peer.accept_pending() {
                        Ok(_) => {
                            session.game = peer
                                .session()
                                .expect("accepted peer session")
                                .game()
                                .clone();
                            String::new()
                        }
                        Err(PeerPlayError::NoInvitation) => "No peer invitation is waiting".into(),
                        Err(error) => format!("Could not accept peer: {error:?}"),
                    };
                    return;
                }
                if matches!(
                    action,
                    SessionAction::ComputerDecrease
                        | SessionAction::ComputerToggle
                        | SessionAction::ComputerIncrease
                ) {
                    if peer.bridge.is_some() {
                        session.feedback =
                            "Computer play is unavailable during a network match".into();
                        return;
                    }
                    match action {
                        SessionAction::ComputerDecrease => computer.difficulty.decrease(),
                        SessionAction::ComputerToggle => computer.enabled = !computer.enabled,
                        SessionAction::ComputerIncrease => computer.difficulty.increase(),
                        _ => unreachable!(),
                    }
                    computer.cancel_thinking();
                    input.pending_column = None;
                    session.feedback = if computer.enabled {
                        format!("Computer difficulty {}", computer.difficulty.value())
                    } else {
                        format!("Computer difficulty {} (off)", computer.difficulty.value())
                    };
                    return;
                }
                if peer.session.is_some() {
                    session.feedback =
                        "Network rematches and resets are reserved for the next protocol revision"
                            .into();
                    return;
                }
                match action {
                    SessionAction::NewRound => {
                        if session.game.round().result() != RoundResult::InProgress {
                            session.game.new_round();
                            session.feedback.clear();
                        }
                    }
                    SessionAction::RequestReset => {
                        if session.game.has_progress() {
                            session.confirm_reset = true;
                            input.pending_column = None;
                        } else {
                            session.game.reset();
                        }
                    }
                    SessionAction::AcceptPeer => unreachable!(),
                    SessionAction::ComputerDecrease
                    | SessionAction::ComputerToggle
                    | SessionAction::ComputerIncrease => unreachable!(),
                    SessionAction::ConfirmReset => {
                        session.game.reset();
                        session.feedback.clear();
                        session.confirm_reset = false;
                        computer.cancel_thinking();
                    }
                    SessionAction::CancelReset => session.confirm_reset = false,
                }
                BackgroundColor(BUTTON_HOVER)
            }
            Interaction::Hovered => BackgroundColor(BUTTON_HOVER),
            Interaction::None => BackgroundColor(BUTTON),
        };
    }
}

fn poll_peer_network(mut peer: ResMut<PeerPlay>, mut game_session: ResMut<GameSession>) {
    if let Err(error) = peer.flush_deferred() {
        peer.status = format!("LXMF retry error: {error:?}");
    }
    let events = {
        let Some(bridge) = &peer.bridge else {
            return;
        };
        let Ok(bridge) = bridge.lock() else {
            peer.status = "LXMF bridge lock failed".into();
            return;
        };
        let mut events = Vec::new();
        loop {
            match bridge.try_receive() {
                Ok(event) => events.push(event),
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    events.push(BridgeEvent::Failed("LXMF bridge disconnected".into()));
                    break;
                }
            }
        }
        events
    };

    for event in events {
        match event {
            BridgeEvent::Inbound(inbound) => {
                if let Some(session) = &mut peer.session {
                    match session.receive(inbound) {
                        Ok(effects) => {
                            game_session.game = session.game().clone();
                            if let Err(error) = peer.submit_effects(effects) {
                                peer.status = format!("LXMF queue error: {error:?}");
                            }
                        }
                        Err(error) => peer.status = format!("Peer message rejected: {error:?}"),
                    }
                } else if matches!(inbound.envelope.body, MessageBody::Invite { .. }) {
                    peer.pending_invitation = Some(inbound);
                    peer.status = "Game invitation received; awaiting acceptance".into();
                }
            }
            BridgeEvent::Sent { .. } => {
                if peer
                    .session
                    .as_ref()
                    .is_some_and(|session| matches!(session.status(), SessionStatus::Inviting))
                {
                    peer.status = "Invitation delivered; waiting for peer".into();
                }
            }
            BridgeEvent::DecodeRejected(error) => {
                peer.status = format!("Ignored invalid 4con message: {error:?}");
            }
            BridgeEvent::Failed(error) => peer.status = format!("LXMF error: {error}"),
        }
    }
}

fn apply_column_selection(
    mut session: ResMut<GameSession>,
    mut input: ResMut<InputState>,
    mut peer: ResMut<PeerPlay>,
    computer: Res<ComputerOpponent>,
) {
    let Some(column) = input.pending_column.take() else {
        return;
    };
    if session.confirm_reset {
        return;
    }
    if computer_owns_turn(&computer, &session, &peer) {
        return;
    }

    if peer.session.is_some() {
        let message_id = peer.next_message_id();
        let turn = peer
            .session
            .as_mut()
            .expect("session checked above")
            .local_turn(column, message_id);
        session.feedback = match turn {
            Ok(effects) => {
                session.game = peer
                    .session
                    .as_ref()
                    .expect("session checked above")
                    .game()
                    .clone();
                match peer.submit_effects(effects) {
                    Ok(true) => {
                        peer.status = "Move queued over LXMF; waiting for acknowledgement".into();
                        String::new()
                    }
                    Ok(false) => "LXMF queue busy; move retained for retry".into(),
                    Err(error) => format!("LXMF queue error: {error:?}"),
                }
            }
            Err(error) => format!("Network move unavailable: {error:?}"),
        };
    } else {
        session.feedback = match session.game.place(column) {
            Ok(_) => String::new(),
            Err(PlacementError::ColumnFull) => format!("Column {} is full", column + 1),
            Err(error) => error.to_string(),
        };
    }
}

fn apply_computer_turn(
    time: Res<Time>,
    mut session: ResMut<GameSession>,
    peer: Res<PeerPlay>,
    mut computer: ResMut<ComputerOpponent>,
) {
    if !computer_owns_turn(&computer, &session, &peer) {
        computer.cancel_thinking();
        return;
    }
    if !computer.thinking {
        computer.thinking = true;
        computer.think_timer.reset();
        session.feedback = format!("Computer level {} is thinking", computer.difficulty.value());
        return;
    }
    computer.think_timer.tick(time.delta());
    if !computer.think_timer.just_finished() {
        return;
    }

    let selected = choose_move(
        session.game.round(),
        computer.difficulty,
        computer.variation,
    );
    computer.variation = computer.variation.wrapping_add(1);
    computer.cancel_thinking();
    session.feedback = match selected {
        Some(column) => match session.game.place(column) {
            Ok(_) => String::new(),
            Err(error) => format!("Computer move failed: {error}"),
        },
        None => "Computer found no legal move".into(),
    };
}

fn computer_owns_turn(computer: &ComputerOpponent, session: &GameSession, peer: &PeerPlay) -> bool {
    computer.enabled
        && peer.bridge.is_none()
        && peer.session.is_none()
        && !session.confirm_reset
        && session.game.round().result() == RoundResult::InProgress
        && session.game.round().active_player() == Player::Yellow
}

fn synchronize_ui(
    session: Res<GameSession>,
    input: Res<InputState>,
    peer: Res<PeerPlay>,
    computer: Res<ComputerOpponent>,
    mut ui: UiBindings,
) {
    let round = session.game.round();
    let winning_line = match round.result() {
        RoundResult::Won { line, .. } => Some(line),
        _ => None,
    };

    let mut preview_column = input.focused_column;
    for (column, interaction, mut background) in &mut ui.columns {
        if *interaction == Interaction::Hovered {
            preview_column = column.0;
        }
        background.0 = if !session.confirm_reset
            && (*interaction == Interaction::Hovered || column.0 == input.focused_column)
        {
            BOARD_HOVER
        } else {
            Color::NONE
        };
    }
    let preview_row = (round.result() == RoundResult::InProgress)
        .then(|| round.next_open_row(preview_column))
        .flatten();

    for (cell, mut background, mut border) in &mut ui.cells {
        background.0 = match round.cell(cell.0) {
            Some(Player::Red) => RED,
            Some(Player::Yellow) => YELLOW,
            None if cell.0.column == preview_column && Some(cell.0.row) == preview_row => {
                match round.active_player() {
                    Player::Red => RED_PREVIEW,
                    Player::Yellow => YELLOW_PREVIEW,
                }
            }
            None => EMPTY_CELL,
        };
        *border = if winning_line.is_some_and(|line| line.contains(&cell.0)) {
            BorderColor::all(WIN_BORDER)
        } else {
            BorderColor::all(BOARD_BLUE)
        };
    }

    ui.turn.0 = match round.result() {
        RoundResult::InProgress => format!(
            "{} TO MOVE",
            round.active_player().to_string().to_uppercase()
        ),
        RoundResult::Won { winner, .. } => format!("{} WINS", winner.to_string().to_uppercase()),
        RoundResult::Draw => "ROUND DRAWN".into(),
    };
    ui.result.0 = if !session.feedback.is_empty() {
        session.feedback.clone()
    } else {
        match round.result() {
            RoundResult::InProgress => "Tap a column or use arrow keys + Enter".into(),
            RoundResult::Won { .. } => "Winning four highlighted - start a new round".into(),
            RoundResult::Draw => "Board full - start a new round".into(),
        }
    };
    for (score, mut text) in &mut ui.scores {
        text.0 = session.game.score(score.0).to_string();
    }
    ui.network.0 = if peer.bridge.is_none() && computer.enabled {
        format!("COMPUTER LEVEL {}", computer.difficulty.value())
    } else {
        peer.status().to_uppercase()
    };
    ui.accept_peer.display = if peer.pending_invitation().is_some() {
        Display::Flex
    } else {
        Display::None
    };
    ui.confirm_panel.display = if session.confirm_reset {
        Display::Flex
    } else {
        Display::None
    };
}

fn apply_responsive_layout(
    window: Single<&Window, With<PrimaryWindow>>,
    safe: Res<SafeAreaInsets>,
    mut nodes: LayoutNodes,
) {
    let metrics = LayoutMetrics::calculate(window.width(), window.height(), *safe);
    nodes.root.padding = UiRect {
        top: px(safe.top + metrics.outer_gap),
        right: px(safe.right + metrics.outer_gap),
        bottom: px(safe.bottom + metrics.outer_gap),
        left: px(safe.left + metrics.outer_gap),
    };
    nodes.content.width = if metrics.portrait {
        percent(100)
    } else {
        px(metrics.board_width + 260.0)
    };
    nodes.board.width = px(metrics.board_width);
    nodes.board.height = px(metrics.board_height);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minimum_portrait_layout_fits_safe_content_width() {
        let safe = SafeAreaInsets {
            top: 20.0,
            right: 8.0,
            bottom: 16.0,
            left: 8.0,
        };
        let layout = LayoutMetrics::calculate(360.0, 640.0, safe);

        assert!(layout.portrait);
        assert!(layout.board_width <= 360.0 - safe.left - safe.right);
        assert!(layout.board_height < 300.0);
    }

    #[test]
    fn landscape_layout_preserves_board_aspect_ratio() {
        let layout = LayoutMetrics::calculate(960.0, 540.0, SafeAreaInsets::default());

        assert!(!layout.portrait);
        assert_eq!(
            layout.board_width / layout.board_height,
            COLUMNS as f32 / ROWS as f32
        );
    }

    #[test]
    fn concurrent_selection_queues_only_the_first_column() {
        let mut input = InputState::default();

        input.queue(2);
        input.queue(5);

        assert_eq!(input.pending_column, Some(2));
    }

    #[test]
    fn computer_only_owns_local_yellow_turns() {
        let computer = ComputerOpponent {
            enabled: true,
            ..default()
        };
        let mut session = GameSession::default();
        let mut peer = PeerPlay::default();

        assert!(!computer_owns_turn(&computer, &session, &peer));
        session.game.place(0).unwrap();
        assert!(computer_owns_turn(&computer, &session, &peer));

        let local = PeerAddress::new("local", "local-delivery");
        let (network, _) = PeerSession::host(local, "remote-delivery", SessionIds::random());
        peer.session = Some(network);
        assert!(!computer_owns_turn(&computer, &session, &peer));
    }
}
