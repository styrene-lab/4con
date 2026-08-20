use bevy::prelude::*;
use bevy::window::{PresentMode, WindowResolution};
use fourcon::FourconPlugin;
use fourcon::app::PeerPlay;
use fourcon::network::mobile::{DirectLaunchOptions, DirectMobileConfig, DirectMobileNode};
use fourcon::network::session::SessionIds;

#[derive(Resource)]
struct DirectNodeResource(DirectMobileNode);

fn main() {
    if let Err(error) = run() {
        eprintln!("4con startup failed: {error}");
        std::process::exit(2);
    }
}

fn run() -> Result<(), Box<dyn std::error::Error>> {
    let launch = DirectLaunchOptions::parse(std::env::args().skip(1))?;
    let mut peer = PeerPlay::default();
    let window_title = match &launch {
        DirectLaunchOptions::Local => "4con",
        DirectLaunchOptions::Host { .. } => "4con - Host",
        DirectLaunchOptions::Join { .. } => "4con - Join",
    };
    let direct_node = match launch {
        DirectLaunchOptions::Local => None,
        DirectLaunchOptions::Host {
            bind_address,
            advertised_address,
            storage_root,
            display_name,
        } => {
            let node = DirectMobileNode::boot(DirectMobileConfig::host(
                storage_root.join("config"),
                storage_root.join("data"),
                bind_address,
                advertised_address,
                display_name.or_else(|| Some("4con host".into())),
            ))?;
            let ticket = node.ticket().expect("host node has a ticket");
            peer.attach(node.local_peer(), node.daemon(), 32)?;
            peer.set_status(format!("Host ticket: {}", ticket.encode()));
            println!("4con host ticket: {}", ticket.encode());
            Some(node)
        }
        DirectLaunchOptions::Join {
            ticket,
            storage_root,
            display_name,
        } => {
            let node = DirectMobileNode::boot(DirectMobileConfig::join(
                storage_root.join("config"),
                storage_root.join("data"),
                ticket.clone(),
                display_name.or_else(|| Some("4con join".into())),
            ))?;
            peer.attach(node.local_peer(), node.daemon(), 32)?;
            peer.host(ticket.delivery_hash, SessionIds::random())
                .map_err(|error| std::io::Error::other(format!("join invitation: {error:?}")))?;
            Some(node)
        }
    };

    let mut app = App::new();
    app.insert_resource(peer)
        .insert_resource(ClearColor(Color::srgb(0.025, 0.035, 0.055)))
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: window_title.into(),
                resolution: WindowResolution::new(480, 800),
                present_mode: PresentMode::AutoVsync,
                resizable: true,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(FourconPlugin);
    if let Some(node) = direct_node {
        app.insert_resource(DirectNodeResource(node));
    }
    app.run();

    if let Some(mut direct) = app.world_mut().remove_resource::<DirectNodeResource>() {
        direct.0.shutdown()?;
    }
    Ok(())
}
