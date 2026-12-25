//! `ferrydrop doctor`

use std::{
    io,
    net::{Ipv4Addr, TcpListener},
};

use ferrydrop_airdrop::{Hardware, wifi::SUPPORTED_ADAPTERS};
use ferrydrop_core::{Settings, network};
use serde::Serialize;

use crate::{
    Outcome,
    args::Cli,
    firewall::{self, Firewall},
    output, session,
};

/// The result of one check.
#[derive(Debug, PartialEq, Eq, Serialize)]
struct Check {
    name: &'static str,
    status: Status,
    message: String,
    /// What to do, or the command to run.
    fix: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Ok,
    /// Sharing works, but not everything does, or it needs a look.
    Warning,
    /// Sharing does not work.
    Problem,
}

#[derive(Serialize)]
#[serde(tag = "event", rename = "report")]
struct Report {
    checks: Vec<Check>,
}

/// Checks this computer, and explains how to fix what is wrong.
pub fn run(cli: &Cli) -> anyhow::Result<Outcome> {
    let settings = Settings::load(&session::config_dir(cli)?)?;
    let port = cli.port.unwrap_or(settings.port);
    let checks = vec![
        check_network(&network::local_addresses()),
        check_port(port),
        check_firewall(firewall::check(port), port),
        check_visibility(&settings),
        check_airdrop(&Hardware::find()),
    ];
    let outcome = if checks.iter().any(|check| check.status == Status::Problem) {
        Outcome::Problem
    } else {
        Outcome::Success
    };

    if cli.json {
        output::json(&Report { checks })?;
    } else {
        for check in &checks {
            println!("{}", describe(check));
        }
    }
    Ok(outcome)
}

fn check(name: &'static str, status: Status, message: impl Into<String>) -> Check {
    Check {
        name,
        status,
        message: message.into(),
        fix: None,
    }
}

impl Check {
    fn fix(mut self, fix: impl Into<String>) -> Self {
        self.fix = Some(fix.into());
        self
    }
}

fn describe(check: &Check) -> String {
    let status = match check.status {
        Status::Ok => "ok     ",
        Status::Warning => "warning",
        Status::Problem => "problem",
    };
    let mut text = format!("{status}  {}: {}", check.name, check.message);
    if let Some(fix) = &check.fix {
        text.push_str("\n         ");
        text.push_str(fix);
    }
    text
}

fn check_network(addresses: &[Ipv4Addr]) -> Check {
    if addresses.is_empty() {
        return check(
            "Network",
            Status::Problem,
            "this computer is not connected to a local network",
        )
        .fix("Connect it to the same network as the other device.");
    }
    let addresses: Vec<String> = addresses.iter().map(Ipv4Addr::to_string).collect();
    check(
        "Network",
        Status::Ok,
        format!("connected as {}", addresses.join(", ")),
    )
}

fn check_port(port: u16) -> Check {
    match TcpListener::bind((Ipv4Addr::UNSPECIFIED, port)) {
        Ok(_) => check("Port", Status::Ok, format!("{port} is free")),
        Err(error) if error.kind() == io::ErrorKind::AddrInUse => check(
            "Port",
            Status::Warning,
            format!("another program uses {port}. This is fine if it is FerryDrop or LocalSend"),
        ),
        Err(error) => check(
            "Port",
            Status::Problem,
            format!("cannot use {port}: {error}"),
        )
        .fix("Choose another port with --port."),
    }
}

fn check_firewall(firewall: Firewall, port: u16) -> Check {
    match firewall {
        Firewall::Off if cfg!(target_os = "linux") => {
            check("Firewall", Status::Ok, "neither ufw nor firewalld is on")
        }
        Firewall::Off => check(
            "Firewall",
            Status::Ok,
            "not checked. Allow FerryDrop when the system asks",
        ),
        Firewall::Open(program) => check(
            "Firewall",
            Status::Ok,
            format!("{} lets other devices use port {port}", program.name()),
        ),
        Firewall::Closed(program) => check(
            "Firewall",
            Status::Problem,
            format!("{} blocks port {port}", program.name()),
        )
        .fix(program.open_command(port)),
        Firewall::Unknown(program) => check(
            "Firewall",
            Status::Warning,
            format!(
                "{} is on. If other devices cannot find this computer, open port {port}",
                program.name()
            ),
        )
        .fix(program.open_command(port)),
    }
}

fn check_visibility(settings: &Settings) -> Check {
    if settings.visible {
        check(
            "Visibility",
            Status::Ok,
            format!("other devices see this one as {:?}", settings.device_name),
        )
    } else {
        check(
            "Visibility",
            Status::Warning,
            "this device is hidden in the app",
        )
        .fix("Turn on the switch at the top of the app.")
    }
}

fn check_airdrop(hardware: &Hardware) -> Check {
    if !cfg!(target_os = "linux") {
        return check(
            "AirDrop",
            Status::Ok,
            "not checked. FerryDrop plans native AirDrop for Linux only",
        );
    }
    if let Some(adapter) = hardware.airdrop_adapters.first() {
        return check(
            "AirDrop",
            Status::Warning,
            format!(
                "the USB adapter {} ({}) can use AirDrop, but this version of FerryDrop cannot yet",
                adapter.chip, adapter.id
            ),
        );
    }

    let message = match hardware.cards.first() {
        Some(card) => format!(
            "not possible, because the Wi-Fi card {} ({}) cannot join the special link that AirDrop uses",
            card.id.as_deref().unwrap_or("without an ID"),
            card.driver.as_deref().unwrap_or("no driver"),
        ),
        None => "not possible without a Wi-Fi card".to_owned(),
    };
    let chips: Vec<String> = SUPPORTED_ADAPTERS
        .iter()
        .map(|adapter| format!("{} ({})", adapter.chip, adapter.id))
        .collect();
    check("AirDrop", Status::Warning, message).fix(format!(
        "Share with an app or a browser instead. A later version will support these USB adapters: {}.",
        chips.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::firewall::Program;

    #[test]
    fn shows_the_command_for_a_closed_port() {
        let check = check_firewall(Firewall::Closed(Program::Ufw), 53317);

        assert_eq!(
            describe(&check),
            "problem  Firewall: ufw blocks port 53317\n         sudo ufw allow 53317"
        );
    }

    #[test]
    fn finds_a_missing_network() {
        assert_eq!(check_network(&[]).status, Status::Problem);
        assert_eq!(
            check_network(&[Ipv4Addr::new(192, 168, 1, 5)]).message,
            "connected as 192.168.1.5"
        );
    }

    #[test]
    fn finds_a_port_in_use() {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)).unwrap();
        let port = listener.local_addr().unwrap().port();

        assert_eq!(check_port(port).status, Status::Warning);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn explains_why_airdrop_is_not_possible() {
        use ferrydrop_airdrop::WifiCard;

        let mut hardware = Hardware {
            cards: vec![WifiCard {
                interface: "wlp3s0".to_owned(),
                driver: Some("brcmfmac".to_owned()),
                id: Some("14e4:43ba".to_owned()),
            }],
            airdrop_adapters: Vec::new(),
        };
        let unsupported = check_airdrop(&hardware);
        assert!(unsupported.message.contains("14e4:43ba (brcmfmac)"));
        assert!(unsupported.fix.unwrap().contains("0e8d:7612"));

        hardware.airdrop_adapters = vec![SUPPORTED_ADAPTERS[0]];
        assert!(check_airdrop(&hardware).message.contains("MT7612U"));
    }
}
