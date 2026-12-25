//! Texts outside the window, such as notifications. They are stored together with those of the
//! window.

use std::{collections::HashMap, sync::LazyLock};

type Texts = HashMap<String, String>;

static ENGLISH: LazyLock<Texts> =
    LazyLock::new(|| parse(include_str!("../../src/lib/messages/en.json")));

fn parse(json: &str) -> Texts {
    serde_json::from_str(json).unwrap_or_else(|error| {
        tracing::error!("the texts cannot be read: {error}");
        Texts::new()
    })
}

/// Returns a text, and fills in values such as `{name}`.
pub fn text(key: &str, values: &[(&str, &str)]) -> String {
    let template = ENGLISH.get(key).map_or(key, String::as_str);
    fill(template, values)
}

/// Replaces every value once, so that a device cannot use a name such as "{files}".
fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    while let Some((before, after)) = rest.split_once('{') {
        result.push_str(before);
        let Some((name, after)) = after.split_once('}') else {
            break;
        };
        if let Some((_, value)) = values.iter().find(|(key, _)| *key == name) {
            result.push_str(value);
        }
        rest = after;
    }
    result.push_str(rest);
    result
}

/// Returns "1 file" or "2 files".
pub fn count_files(count: usize) -> String {
    let key = if count == 1 {
        "files.one"
    } else {
        "files.other"
    };
    text(key, &[("count", &count.to_string())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_in_values() {
        assert_eq!(text("sendTo", &[("name", "Phone")]), "Send to Phone");
        assert_eq!(count_files(1), "1 file");
        assert_eq!(count_files(2), "2 files");
    }

    #[test]
    fn a_name_cannot_use_other_values() {
        let values = [("name", "{files}"), ("files", "2 files")];

        assert_eq!(
            fill("{name} sends {files}", &values),
            "{files} sends 2 files"
        );
    }
}
