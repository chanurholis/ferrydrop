//! `ferrydrop receive`

use std::io::{self, BufRead, IsTerminal, Write};

use anyhow::{Context, bail};
use ferrydrop_core::{Direction, Event, Transfer, TransferState, text::clean_text};
use indicatif::HumanBytes;
use tokio::sync::mpsc;

use crate::{
    Outcome,
    args::{Cli, ReceiveArgs},
    output::{self, Progress},
    session::Session,
};

/// Waits for files until the user stops it.
pub async fn run(cli: &Cli, options: &ReceiveArgs) -> anyhow::Result<Outcome> {
    if !options.yes && !io::stdin().is_terminal() {
        bail!("there is no terminal to ask in; use --yes to accept everything");
    }

    let mut session = Session::start(cli, options.dir.clone()).await?;
    println!(
        "Ready to receive as {:?} on port {}. Press Ctrl+C to stop.",
        session.name,
        session.node.port()
    );
    let result = tokio::select! {
        result = receive(&mut session, options) => result,
        _ = tokio::signal::ctrl_c() => Ok(Outcome::Success),
    };
    session.node.stop().await;
    result
}

async fn receive(session: &mut Session, options: &ReceiveArgs) -> anyhow::Result<Outcome> {
    let mut answers = Answers::default();
    let mut progress = Progress::new();
    let mut asked: Option<String> = None;

    loop {
        let event = tokio::select! {
            event = session.events.recv() => event.context("the network code stopped")?,
            accept = answers.next(), if asked.is_some() => {
                if let Some(id) = asked.take()
                    && !session.node.answer(&id, accept)
                {
                    println!("The sender did not wait.");
                }
                continue;
            }
        };

        match event {
            Event::Offer { offer } => {
                println!("{}", output::offer(&offer));
                if options.yes {
                    session.node.answer(&offer.id, true);
                } else {
                    print!("Accept? [y/N] ");
                    io::stdout().flush()?;
                    asked = Some(offer.id);
                }
            }
            Event::OfferWithdrawn { id } => {
                if asked.as_ref() == Some(&id) {
                    asked = None;
                    println!("\nThe sender did not wait.");
                }
            }
            Event::Message { sender, text } => {
                println!("{}: {}", sender.name, clean_text(&text));
                if options.once {
                    return Ok(Outcome::Success);
                }
            }
            Event::Transfer { transfer } if transfer.direction == Direction::Receive => {
                progress.update(&transfer);
                if transfer.state.is_final() {
                    let outcome = report(&transfer);
                    if options.once {
                        return outcome;
                    }
                    if let Err(error) = outcome {
                        eprintln!("Error: {error:#}");
                    }
                    progress = Progress::new();
                }
            }
            // This command has no page for browsers.
            Event::Devices { .. } | Event::Transfer { .. } | Event::SharingEnded { .. } => {}
        }
    }
}

fn report(transfer: &Transfer) -> anyhow::Result<Outcome> {
    for path in &transfer.saved {
        println!("Saved {}", path.display());
    }
    match transfer.state {
        TransferState::Failed => bail!("{}", output::problem(transfer)),
        TransferState::Cancelled => {
            println!("The transfer was cancelled.");
            Ok(Outcome::Cancelled)
        }
        _ => {
            println!(
                "Received {} ({}) from {}.",
                output::files(transfer.files_done),
                HumanBytes(transfer.bytes_done),
                transfer.peer
            );
            Ok(Outcome::Success)
        }
    }
}

/// Reads answers from the terminal without blocking the network code.
#[derive(Default)]
struct Answers {
    lines: Option<mpsc::UnboundedReceiver<String>>,
}

impl Answers {
    /// Waits for the next answer. Only "y" and "yes" accept.
    async fn next(&mut self) -> bool {
        let lines = self.lines.get_or_insert_with(read_lines);
        let answer = lines.recv().await.unwrap_or_default();
        matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
    }
}

fn read_lines() -> mpsc::UnboundedReceiver<String> {
    let (sender, receiver) = mpsc::unbounded_channel();
    // A plain thread does not stop the program from closing while it waits for input.
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}
