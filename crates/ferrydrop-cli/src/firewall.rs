//! Finds out whether a firewall on this computer blocks other devices.

use std::{fs, io, process::Command};

/// What is known about the firewall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Firewall {
    /// No known firewall is on.
    Off,
    /// The port is open.
    Open(Program),
    /// The port is closed.
    Closed(Program),
    /// The firewall is on, but only an administrator can read its rules.
    Unknown(Program),
}

/// The firewalls that this program understands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Program {
    /// The usual firewall of Ubuntu.
    Ufw,
    /// The usual firewall of Fedora and openSUSE.
    Firewalld,
}

impl Program {
    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ufw => "ufw",
            Self::Firewalld => "firewalld",
        }
    }

    /// The command that opens the port.
    pub fn open_command(self, port: u16) -> String {
        match self {
            Self::Ufw => format!("sudo ufw allow {port}"),
            Self::Firewalld => format!(
                "sudo firewall-cmd --permanent --add-port={port}/tcp --add-port={port}/udp && \
                 sudo firewall-cmd --reload"
            ),
        }
    }
}

/// Checks the firewalls that are common on Linux.
pub fn check(port: u16) -> Firewall {
    let config = fs::read_to_string("/etc/ufw/ufw.conf").unwrap_or_default();
    if is_ufw_on(&config) {
        return match fs::read_to_string("/etc/ufw/user.rules") {
            Ok(rules) => ufw(&rules, port),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Firewall::Closed(Program::Ufw),
            Err(_) => Firewall::Unknown(Program::Ufw),
        };
    }

    if firewalld("--state") != Some(true) {
        return Firewall::Off;
    }
    let open = ["tcp", "udp"].map(|protocol| firewalld(&format!("--query-port={port}/{protocol}")));
    match open {
        [Some(true), Some(true)] => Firewall::Open(Program::Firewalld),
        [Some(_), Some(_)] => Firewall::Closed(Program::Firewalld),
        _ => Firewall::Unknown(Program::Firewalld),
    }
}

fn is_ufw_on(config: &str) -> bool {
    config
        .lines()
        .filter_map(|line| line.trim().strip_prefix("ENABLED="))
        .any(|value| value.trim_matches(['"', '\'']).eq_ignore_ascii_case("yes"))
}

fn ufw(rules: &str, port: u16) -> Firewall {
    if ["tcp", "udp"]
        .iter()
        .all(|protocol| ufw_allows(rules, protocol, port))
    {
        Firewall::Open(Program::Ufw)
    } else {
        Firewall::Closed(Program::Ufw)
    }
}

/// The file has a line such as `### tuple ### allow tcp 53317 0.0.0.0/0 any 0.0.0.0/0 in` for each
/// rule.
fn ufw_allows(rules: &str, protocol: &str, port: u16) -> bool {
    rules
        .lines()
        .filter_map(|line| line.strip_prefix("### tuple ### allow "))
        .any(|rule| {
            let mut words = rule.split_whitespace();
            let allowed_protocol = words.next().unwrap_or_default();
            let ports = words.next().unwrap_or_default();
            [protocol, "any"].contains(&allowed_protocol)
                && ports.split(',').any(|ports| contains(ports, port))
        })
}

/// Whether `port` is in `ports`, which is a number, a range such as `100:200`, or `any`.
fn contains(ports: &str, port: u16) -> bool {
    let (first, last) = ports.split_once(':').unwrap_or((ports, ports));
    ports == "any"
        || matches!(
            (first.parse::<u16>(), last.parse::<u16>()),
            (Ok(first), Ok(last)) if (first..=last).contains(&port)
        )
}

/// Asks firewalld a question. Returns `None` if there is no answer.
fn firewalld(question: &str) -> Option<bool> {
    let output = Command::new("firewall-cmd").arg(question).output().ok()?;
    match output.stdout.trim_ascii() {
        b"yes" | b"running" => Some(true),
        b"no" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_whether_ufw_is_on() {
        assert!(is_ufw_on("# ENABLED=no\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!is_ufw_on("ENABLED=no\n"));
        assert!(!is_ufw_on(""));
    }

    #[test]
    fn needs_both_protocols() {
        let rule = |protocol: &str, ports: &str| {
            format!("### tuple ### allow {protocol} {ports} 0.0.0.0/0 any 0.0.0.0/0 in\n")
        };
        let open = Firewall::Open(Program::Ufw);
        let closed = Firewall::Closed(Program::Ufw);

        assert_eq!(ufw(&rule("any", "53317"), 53317), open);
        assert_eq!(ufw(&rule("tcp", "53317"), 53317), closed);
        assert_eq!(ufw(&rule("any", "80,53300:53400"), 53317), open);
        assert_eq!(ufw(&rule("any", "22"), 53317), closed);
        assert_eq!(
            ufw(&rule("any", "53317").replace("allow", "deny"), 53317),
            closed
        );
    }

    #[test]
    fn shows_the_command_that_opens_the_port() {
        assert_eq!(Program::Ufw.open_command(53317), "sudo ufw allow 53317");
    }
}
