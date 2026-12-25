//! The texts of the page, in the language of the browser.

use axum::http::{HeaderMap, header::ACCEPT_LANGUAGE};

/// All texts of the page in one language.
pub(crate) struct Texts {
    /// The language for the browser, such as "en".
    pub language: &'static str,
    pub download: &'static str,
    /// Stands before the name of this device.
    pub send_to: &'static str,
    pub choose_files: &'static str,
    pub not_encrypted: &'static str,
    pub enter_pin: &'static str,
    /// Stands before the name of this device.
    pub pin_is_shown_on: &'static str,
    pub wrong_pin: &'static str,
    pub continue_: &'static str,
    pub sent: &'static str,
    /// Stands before the reason.
    pub failed: &'static str,
    pub connection_closed: &'static str,
    pub file_is_gone: &'static str,
    pub disk_full: &'static str,
    pub not_saved: &'static str,
    pub busy: &'static str,
}

static ENGLISH: Texts = Texts {
    language: "en",
    download: "Download",
    send_to: "Send to",
    choose_files: "Choose files",
    not_encrypted: "This page is not encrypted. Do not use it on public Wi-Fi.",
    enter_pin: "Enter the PIN",
    pin_is_shown_on: "It is shown on",
    wrong_pin: "This PIN is wrong.",
    continue_: "Continue",
    sent: "Sent",
    failed: "Failed:",
    connection_closed: "The connection was closed.",
    file_is_gone: "This file is no longer available.",
    disk_full: "There is not enough space for this file.",
    not_saved: "The file could not be saved.",
    busy: "Too many transfers at the same time. Try again in a moment.",
};

static INDONESIAN: Texts = Texts {
    language: "id",
    download: "Unduh",
    send_to: "Kirim ke",
    choose_files: "Pilih berkas",
    not_encrypted: "Halaman ini tidak terenkripsi. Jangan gunakan di Wi-Fi umum.",
    enter_pin: "Masukkan PIN",
    pin_is_shown_on: "PIN ditampilkan di",
    wrong_pin: "PIN ini salah.",
    continue_: "Lanjutkan",
    sent: "Terkirim",
    failed: "Gagal:",
    connection_closed: "Koneksi terputus.",
    file_is_gone: "Berkas ini sudah tidak tersedia.",
    disk_full: "Ruang penyimpanan tidak cukup untuk berkas ini.",
    not_saved: "Berkas tidak bisa disimpan.",
    busy: "Terlalu banyak transfer bersamaan. Coba lagi sebentar lagi.",
};

impl Texts {
    /// Uses the first language that the browser asks for, or English.
    pub(crate) fn for_browser(headers: &HeaderMap) -> &'static Self {
        let wanted = headers
            .get(ACCEPT_LANGUAGE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let first = wanted.split([',', ';', '-']).next().unwrap_or_default();
        if first.trim().eq_ignore_ascii_case(INDONESIAN.language) {
            &INDONESIAN
        } else {
            &ENGLISH
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn language(wanted: &'static str) -> &'static str {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_LANGUAGE, HeaderValue::from_static(wanted));
        Texts::for_browser(&headers).language
    }

    #[test]
    fn uses_the_first_language_of_the_browser() {
        assert_eq!(language("id-ID,id;q=0.9,en;q=0.8"), "id");
        assert_eq!(language("id"), "id");
        assert_eq!(language("en-US,id;q=0.5"), "en");
        assert_eq!(language("de"), "en");
        assert_eq!(Texts::for_browser(&HeaderMap::new()).language, "en");
    }
}
