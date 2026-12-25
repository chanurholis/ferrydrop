//! Builds the pages.

use crate::{sharing::Share, texts::Texts};

/// The page with the shared files and the upload button.
pub(crate) fn files(share: &Share, texts: &Texts) -> String {
    let base = &share.base;
    let list: String = share
        .files
        .iter()
        .enumerate()
        .map(|(index, file)| {
            format!(
                "<li><a href=\"{base}/files/{index}\" download><span>{}</span> <small>{}</small></a></li>",
                escape(&file.name),
                size(file.size)
            )
        })
        .collect();
    let downloads = if list.is_empty() {
        String::new()
    } else {
        format!(
            "<section><h2>{}</h2><ul>{list}</ul></section>",
            texts.download
        )
    };

    layout(
        share,
        texts,
        &format!(
            r#"{downloads}
<section>
  <h2>{send_to} {name}</h2>
  <label class="button">{choose_files}<input id="files" type="file" multiple></label>
  <ul id="uploads" aria-live="polite"></ul>
</section>
<p class="hint">{not_encrypted}</p>
<script src="{base}/page.js" data-upload="{base}/upload/" data-sent="{sent}" data-failed="{failed}"
  data-closed="{connection_closed}"></script>"#,
            name = escape(&share.name),
            send_to = texts.send_to,
            choose_files = texts.choose_files,
            not_encrypted = texts.not_encrypted,
            sent = texts.sent,
            failed = texts.failed,
            connection_closed = texts.connection_closed,
        ),
    )
}

/// The page that asks for the PIN.
pub(crate) fn pin(share: &Share, texts: &Texts, wrong: bool) -> String {
    let problem = if wrong {
        format!("<p role=\"alert\">{}</p>", texts.wrong_pin)
    } else {
        String::new()
    };
    layout(
        share,
        texts,
        &format!(
            r#"<section>
  <h2>{enter_pin}</h2>
  <p>{pin_is_shown_on} {name}.</p>
  {problem}
  <form method="post" action="{base}/pin">
    <input name="pin" inputmode="numeric" autocomplete="off" aria-label="PIN" required autofocus>
    <button class="button">{continue_}</button>
  </form>
</section>"#,
            name = escape(&share.name),
            base = share.base,
            enter_pin = texts.enter_pin,
            pin_is_shown_on = texts.pin_is_shown_on,
            continue_ = texts.continue_,
        ),
    )
}

fn layout(share: &Share, texts: &Texts, content: &str) -> String {
    format!(
        r#"<!doctype html>
<html lang="{language}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex">
<title>FerryDrop: {name}</title>
<link rel="stylesheet" href="{base}/page.css">
</head>
<body>
<main>
<h1>{name}</h1>
{content}
</main>
</body>
</html>
"#,
        name = escape(&share.name),
        base = share.base,
        language = texts.language,
    )
}

/// Makes a text safe inside HTML. File names can hold anything.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#39;"),
            character => escaped.push(character),
        }
    }
    escaped
}

/// Returns a size such as "1.5 MB".
fn size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["kB", "MB", "GB", "TB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    // 999.95 would be shown as "1000.0".
    while value >= 999.95 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_add_html() {
        assert_eq!(
            escape(r#"<img src=x onerror="a('b')">&.png"#),
            "&lt;img src=x onerror=&quot;a(&#39;b&#39;)&quot;&gt;&amp;.png"
        );
    }

    #[test]
    fn shows_sizes_with_a_fitting_unit() {
        assert_eq!(size(999), "999 B");
        assert_eq!(size(1_500), "1.5 kB");
        assert_eq!(size(999_990), "1.0 MB");
        assert_eq!(size(5_000_000_000), "5.0 GB");
    }
}
