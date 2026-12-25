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

    if cli.json && !options.yes {
        bail!("--json cannot ask; use --yes to accept everything");
    }

    let mut session = Session::start(cli, options.dir.clone()).await?;
    let port = session.node.port();
    if cli.json {
        output::json(&session.ready())?;
    } else {
        println!(
            "Ready to receive as {:?} on port {port}. Press Ctrl+C to stop.",
            session.name
        );
    }
    let result = tokio::select! {
        result = receive(&mut session, options, cli.json) => result,
        _ = tokio::signal::ctrl_c() => Ok(Outcome::Success),
    };
    session.node.stop().await;
    result
}

async fn receive(
    session: &mut Session,
    options: &ReceiveArgs,
    json: bool,
) -> anyhow::Result<Outcome> {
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

        if json {
            output::json(&event)?;
        }
        match event {
            Event::Offer { offer } if json => {
                session.node.answer(&offer.id, true);
            }
            Event::Offer { offer } => {
                println!("{}", output::offer(&offer));
                if options.yes {
                    session.node.answer(&offer.id, true);
                } else {
                    // An answer that came too late belongs to an older question.
                    answers.forget();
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
            Event::Message {
                sender,
                trust,
                text,
            } => {
                if !json {
                    if let Some(warning) = output::warning(&sender, trust) {
                        println!("{warning}");
                    }
                    println!("{}: {}", sender.name, clean_text(&text));
                }
                if options.once {
                    return Ok(Outcome::Success);
                }
            }
            Event::Transfer { transfer } if transfer.direction == Direction::Receive => {
                if !json {
                    progress.update(&transfer);
                }
                if transfer.state.is_final() {
                    let outcome = report(&transfer, json);
                    if options.once {
                        return outcome;
                    }
                    if let Err(error) = outcome
                        && !json
                    {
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

fn report(transfer: &Transfer, json: bool) -> anyhow::Result<Outcome> {
    if !json {
        for path in &transfer.saved {
            println!("Saved {}", path.display());
        }
    }
    match transfer.state {
        // The last line already has the result.
        TransferState::Done if json => Ok(Outcome::Success),
        TransferState::Cancelled if json => Ok(Outcome::Cancelled),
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
    /// Ignores everything that was typed until now.
    fn forget(&mut self) {
        while let Some(Ok(_)) = self.lines.as_mut().map(mpsc::UnboundedReceiver::try_recv) {}
    }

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
