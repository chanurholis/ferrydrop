//! The `ferrydrop` command.

mod args;
mod doctor;
mod firewall;
mod output;
mod receive;
mod send;
mod session;

use std::{process::ExitCode, time::Duration};

use clap::Parser;
use ferrydrop_core::Event;
use tracing_subscriber::filter::LevelFilter;

use crate::{
    args::{Cli, Command, ListArgs},
    output::Notice,
    session::Session,
};

/// How a command ended without an error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Everything worked.
    Success,
    /// The other person said no.
    Refused,
    /// Someone stopped the transfer.
    Cancelled,
    /// A check found a problem.
    Problem,
}

impl From<Outcome> for ExitCode {
    fn from(outcome: Outcome) -> Self {
        match outcome {
            Outcome::Success => Self::SUCCESS,
            Outcome::Refused => Self::from(3),
            Outcome::Cancelled => Self::from(4),
            Outcome::Problem => Self::FAILURE,
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    start_logging();

    let result = match &cli.command {
        Command::List(options) => list(&cli, options).await,
        Command::Send(options) => send::run(&cli, options).await,
        Command::Receive(options) => receive::run(&cli, options).await,
        Command::Doctor => doctor::run(&cli),
    };
    match result {
        Ok(outcome) => outcome.into(),
        Err(error) => {
            let message = format!("{error:#}");
            let error = Notice::Error { message: &message };
            if !cli.json || output::json(&error).is_err() {
                eprintln!("Error: {message}");
            }
            ExitCode::FAILURE
        }
    }
}

/// Shows problems of the network code only when `FERRYDROP_LOG` is set, for example to `debug`.
fn start_logging() {
    let level = std::env::var("FERRYDROP_LOG")
        .ok()
        .and_then(|level| level.parse().ok())
        .unwrap_or(LevelFilter::OFF);
    tracing_subscriber::fmt()
        .with_max_level(level)
        .with_writer(std::io::stderr)
        .init();
}

async fn list(cli: &Cli, options: &ListArgs) -> anyhow::Result<Outcome> {
    let session = Session::start(cli, None).await?;
    tokio::select! {
        () = tokio::time::sleep(Duration::from_secs(options.wait)) => {}
        _ = tokio::signal::ctrl_c() => {}
    }

    let devices = session.node.devices();
    session.node.stop().await;
    if cli.json {
        output::json(&Event::Devices { devices })?;
        return Ok(Outcome::Success);
    }
    if devices.is_empty() {
        eprintln!("No devices found. Open FerryDrop or LocalSend on the other device.");
    }
    for device in devices {
        println!("{}", output::device(&device));
    }
    Ok(Outcome::Success)
}
