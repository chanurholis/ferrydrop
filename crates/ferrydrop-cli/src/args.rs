//! The command line options.

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

/// Send files, text and links to nearby devices.
///
/// Works with every device on the same network that has the FerryDrop or LocalSend app.
#[derive(Debug, Parser)]
#[command(
    name = "ferrydrop",
    version,
    after_help = "Exit codes:\n  0  success\n  1  something went wrong\n  2  the command is not valid\n  3  the other person refused\n  4  the transfer was cancelled"
)]
pub struct Cli {
    /// The name that other devices see
    #[arg(long, global = true)]
    pub name: Option<String>,

    /// The port to listen on
    #[arg(long, global = true)]
    pub port: Option<u16>,

    /// The folder for settings and the device identity
    #[arg(long, global = true, value_name = "FOLDER")]
    pub config_dir: Option<PathBuf>,

    /// Write one JSON object per line, for scripts
    #[arg(long, global = true)]
    pub json: bool,

    /// What to do
    #[command(subcommand)]
    pub command: Command,
}

/// What to do.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Show nearby devices
    List(ListArgs),
    /// Send files, a text or a link to a device
    Send(SendArgs),
    /// Wait for files from other devices
    Receive(ReceiveArgs),
    /// Check the network, the firewall and the Wi-Fi card
    Doctor,
}

/// Options of `ferrydrop list`.
#[derive(Debug, Args)]
pub struct ListArgs {
    /// How many seconds to look for devices
    #[arg(long, default_value_t = 5, value_name = "SECONDS")]
    pub wait: u64,
}

/// Options of `ferrydrop send`.
#[derive(Debug, Args)]
pub struct SendArgs {
    /// The device: its name, or its IP address with an optional port
    #[arg(long, short, value_name = "DEVICE")]
    pub to: String,

    /// Send this text or link instead of files
    #[arg(long, value_name = "TEXT", conflicts_with = "files")]
    pub text: Option<String>,

    /// The PIN, if the other device asks for one
    #[arg(long)]
    pub pin: Option<String>,

    /// How many seconds to look for the device
    #[arg(long, default_value_t = 10, value_name = "SECONDS")]
    pub wait: u64,

    /// The files and folders to send
    #[arg(value_name = "FILE", required_unless_present = "text")]
    pub files: Vec<PathBuf>,
}

/// Options of `ferrydrop receive`.
#[derive(Debug, Args)]
pub struct ReceiveArgs {
    /// Save files here instead of the folder from the settings
    #[arg(long, value_name = "FOLDER")]
    pub dir: Option<PathBuf>,

    /// Accept everything without asking. Only use this on a network you trust
    #[arg(long, short)]
    pub yes: bool,

    /// Stop after the first transfer or message
    #[arg(long)]
    pub once: bool,
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn options_are_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn sending_needs_files_or_a_text() {
        let parse = |options: &[&str]| {
            Cli::try_parse_from(["ferrydrop", "send", "--to", "Phone"].iter().chain(options))
        };

        assert!(parse(&[]).is_err());
        assert!(parse(&["a.txt", "b.txt"]).is_ok());
        assert!(parse(&["--text", "hello"]).is_ok());
        assert!(parse(&["--text", "hello", "a.txt"]).is_err());
    }
}
