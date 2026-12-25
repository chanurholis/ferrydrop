//! Shows devices, sizes and progress.

use ferrydrop_core::{Device, Offer, Transfer, TransferState, Trust};
use indicatif::{HumanBytes, HumanDuration, ProgressBar, ProgressStyle};

const MAX_LISTED_FILES: usize = 10;

/// One line about a device.
pub fn device(device: &Device) -> String {
    match &device.model {
        Some(model) => format!("{}  ({model}, {})", device.name, device.address),
        None => format!("{}  ({})", device.name, device.address),
    }
}

/// What another device wants to send.
pub fn offer(offer: &Offer) -> String {
    let count = offer.files.len();
    let mut lines = Vec::new();
    if offer.trust == Trust::Changed {
        lines.push(format!(
            "Warning: this is not the {} that you trust. The app was installed again on that device, or \
             somebody pretends to be it.",
            offer.sender.name
        ));
    }
    lines.push(format!(
        "{} wants to send {} ({}):",
        offer.sender.name,
        files(count),
        HumanBytes(offer.total_bytes)
    ));
    for file in offer.files.iter().take(MAX_LISTED_FILES) {
        lines.push(format!("  {}  {}", file.name, HumanBytes(file.size)));
    }
    if count > MAX_LISTED_FILES {
        lines.push(format!("  and {} more", count - MAX_LISTED_FILES));
    }
    lines.join("\n")
}

/// "1 file" or "2 files".
pub fn files(count: usize) -> String {
    if count == 1 {
        "1 file".to_owned()
    } else {
        format!("{count} files")
    }
}

/// Why a transfer did not work.
pub fn problem(transfer: &Transfer) -> &str {
    transfer.error.as_deref().unwrap_or("unknown problem")
}

/// The progress of one transfer. It is only shown when a person is watching.
pub struct Progress {
    bar: ProgressBar,
}

impl Progress {
    /// Creates a hidden progress bar that appears with the first update.
    pub fn new() -> Self {
        let bar = ProgressBar::new(0);
        // The template is fixed, so if it was wrong, the default style is good enough.
        if let Ok(style) = ProgressStyle::with_template("{bar:30} {percent:>3}%  {msg}") {
            bar.set_style(style);
        }
        Self { bar }
    }

    /// Shows the current state, and removes the bar when the transfer ended.
    pub fn update(&self, transfer: &Transfer) {
        if transfer.state.is_final() {
            self.bar.finish_and_clear();
            return;
        }

        let message = match (transfer.state, transfer.seconds_left()) {
            (TransferState::Waiting, _) => format!("waiting for {}", transfer.peer),
            (_, Some(seconds)) => format!(
                "{}/s, {} left",
                HumanBytes(transfer.bytes_per_second),
                HumanDuration(std::time::Duration::from_secs(seconds))
            ),
            (_, None) => format!("{}/s", HumanBytes(transfer.bytes_per_second)),
        };
        self.bar.set_length(transfer.bytes_total);
        self.bar.set_position(transfer.bytes_done);
        self.bar.set_message(message);
    }
}
