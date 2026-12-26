//! `ferrydrop send`

use std::time::Duration;

use anyhow::{Context, bail};
use ferrydrop_core::{Device, Direction, Event, Transfer, TransferState};
use ferrydrop_localsend::Content;
use indicatif::HumanBytes;
use tokio::sync::mpsc;

use crate::{
    Outcome,
    args::{Cli, SendArgs},
    output::{self, Progress},
    session::Session,
};

/// Finds the device, sends everything and waits for the result.
pub async fn run(cli: &Cli, options: &SendArgs) -> anyhow::Result<Outcome> {
    let mut session = Session::start(cli, None).await?;
    if cli.json {
        output::json(&session.ready())?;
    }
    let result = send(&mut session, options, cli.json).await;
    session.node.stop().await;
    result
}

async fn send(session: &mut Session, options: &SendArgs, json: bool) -> anyhow::Result<Outcome> {
    let device = find(session, options).await?;
    let content = match &options.text {
        Some(text) => Content::Text(text.clone()),
        None => Content::Files(options.files.clone()),
    };
    let id = session
        .node
        .send(&device.id, content, options.pin.clone())
        .await?;

    let transfer = tokio::select! {
        transfer = wait(&session.node, &mut session.events, json) => transfer?,
        _ = tokio::signal::ctrl_c() => {
            session.node.cancel(&id).await;
            wait(&session.node, &mut session.events, json).await?
        }
    };
    match transfer.state {
        // The last line already has the result.
        TransferState::Done if json => Ok(Outcome::Success),
        TransferState::Refused => {
            eprintln!("{} refused.", transfer.peer);
            Ok(Outcome::Refused)
        }
        TransferState::Cancelled => {
            eprintln!("The transfer was cancelled.");
            Ok(Outcome::Cancelled)
        }
        TransferState::Failed => bail!("{}", output::problem(&transfer)),
        _ if transfer.is_text => {
            println!("Sent the text to {}.", transfer.peer);
            Ok(Outcome::Success)
        }
        _ => {
            println!(
                "Sent {} ({}) to {}.",
                output::files(transfer.files_done),
                HumanBytes(transfer.bytes_done),
                transfer.peer
            );
            Ok(Outcome::Success)
        }
    }
}

async fn find(session: &mut Session, options: &SendArgs) -> anyhow::Result<Device> {
    let wanted = options.to.trim();
    if wanted.parse::<std::net::IpAddr>().is_ok() || wanted.parse::<std::net::SocketAddr>().is_ok()
    {
        return Ok(session.node.add_device(wanted).await?);
    }

    let search = async {
        loop {
            if let Event::Devices { devices } = next(&session.node, &mut session.events).await? {
                let mut matches = devices
                    .into_iter()
                    .filter(|device| device.name.eq_ignore_ascii_case(wanted));
                match (matches.next(), matches.next()) {
                    (Some(device), None) => return Ok(device),
                    (Some(_), Some(_)) => {
                        bail!("more than one device is called {wanted:?}; use its IP address")
                    }
                    (None, _) => {}
                }
            }
        }
    };
    tokio::time::timeout(Duration::from_secs(options.wait), search)
        .await
        .with_context(|| {
            format!("no device called {wanted:?} was found; run \"ferrydrop list\" to see all")
        })?
}

async fn wait(
    node: &ferrydrop_localsend::Node,
    events: &mut mpsc::UnboundedReceiver<Event>,
    json: bool,
) -> anyhow::Result<Transfer> {
    let progress = Progress::new();
    loop {
        if let Event::Transfer { transfer } = next(node, events).await?
            && transfer.direction == Direction::Send
        {
            if json {
                let transfer = transfer.clone();
                output::json(&Event::Transfer { transfer })?;
            } else {
                progress.update(&transfer);
            }
            if transfer.state.is_final() {
                return Ok(transfer);
            }
        }
    }
}

/// The next event. This command only sends, so offers from others are refused.
async fn next(
    node: &ferrydrop_localsend::Node,
    events: &mut mpsc::UnboundedReceiver<Event>,
) -> anyhow::Result<Event> {
    let event = events.recv().await.context("the network code stopped")?;
    if let Event::Offer { offer } = &event {
        node.answer(&offer.id, false);
    }
    Ok(event)
}
