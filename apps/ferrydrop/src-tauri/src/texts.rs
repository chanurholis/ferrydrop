//! Texts outside the window, such as notifications. They are stored together with those of the
//! window.

use std::{
    collections::HashMap,
    sync::{LazyLock, PoisonError, RwLock},
};

use ferrydrop_core::{Language, Problem, ProblemKind};
use serde::de::DeserializeOwned;

type Texts = HashMap<String, String>;

static ENGLISH: LazyLock<Texts> =
    LazyLock::new(|| parse(include_str!("../../src/lib/messages/en.json")));
static INDONESIAN: LazyLock<Texts> =
    LazyLock::new(|| parse(include_str!("../../src/lib/messages/id.json")));
/// Problems already have an explanation in English.
static INDONESIAN_PROBLEMS: LazyLock<HashMap<ProblemKind, String>> =
    LazyLock::new(|| parse(include_str!("../../src/lib/messages/problems.id.json")));

static IN_USE: RwLock<Translation> = RwLock::new(Translation::English);

/// A language that the app is translated to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Translation {
    English,
    Indonesian,
}

impl Translation {
    /// The short name of the language.
    pub fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Indonesian => "id",
        }
    }

    /// Finds the translation for the choice of the user. `system` is a name such as "id-ID".
    fn find(choice: Language, system: &str) -> Self {
        let code = system.split(['-', '_']).next().unwrap_or_default();
        match choice {
            Language::System if code.eq_ignore_ascii_case("id") => Self::Indonesian,
            Language::System | Language::English => Self::English,
            Language::Indonesian => Self::Indonesian,
        }
    }

    fn texts(self) -> &'static Texts {
        match self {
            Self::English => &ENGLISH,
            Self::Indonesian => &INDONESIAN,
        }
    }

    fn explain(self, problem: &Problem) -> String {
        let template = match self {
            Self::English => None,
            Self::Indonesian => INDONESIAN_PROBLEMS.get(&problem.kind),
        };
        template.map_or_else(
            || problem.message.clone(),
            |template| fill(template, &[("detail", &problem.detail)]),
        )
    }
}

fn parse<T: DeserializeOwned + Default>(json: &str) -> T {
    serde_json::from_str(json).unwrap_or_else(|error| {
        tracing::error!("the texts cannot be read: {error}");
        T::default()
    })
}

/// Changes the language of all texts from now on.
pub fn use_language(choice: Language, system: &str) {
    // The value is always valid, even if another thread stopped while it used it.
    *IN_USE.write().unwrap_or_else(PoisonError::into_inner) = Translation::find(choice, system);
}

/// The language in use.
pub fn in_use() -> Translation {
    *IN_USE.read().unwrap_or_else(PoisonError::into_inner)
}

/// Returns a text, and fills in values such as `{name}`.
pub fn text(key: &str, values: &[(&str, &str)]) -> String {
    let template = in_use().texts().get(key).map_or(key, String::as_str);
    fill(template, values)
}

/// Explains why something did not work.
#[cfg(desktop)]
pub fn explain(problem: &Problem) -> String {
    in_use().explain(problem)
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
    fn follows_the_system_until_the_user_chooses() {
        let find = Translation::find;

        assert_eq!(find(Language::System, "id-ID"), Translation::Indonesian);
        assert_eq!(find(Language::System, "de-DE"), Translation::English);
        assert_eq!(find(Language::English, "id-ID"), Translation::English);
        assert_eq!(find(Language::Indonesian, "en-US"), Translation::Indonesian);
    }

    #[test]
    fn every_text_is_translated() {
        let mut english: Vec<_> = ENGLISH.keys().collect();
        let mut indonesian: Vec<_> = INDONESIAN.keys().collect();
        english.sort();
        indonesian.sort();

        assert!(!english.is_empty());
        assert_eq!(english, indonesian);
    }

    #[test]
    fn explains_problems_in_the_language_of_the_user() {
        let problem = Problem::new(ProblemKind::NotAFolder, "/tmp/a", "/tmp/a is not a folder");

        assert_eq!(
            Translation::English.explain(&problem),
            "/tmp/a is not a folder"
        );
        assert_eq!(
            Translation::Indonesian.explain(&problem),
            "/tmp/a bukan folder"
        );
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
