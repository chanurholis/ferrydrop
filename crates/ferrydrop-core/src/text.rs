//! Makes text from the network safe to show.

const MAX_CHARACTERS: usize = 100;

/// Whether a character can hide or change the text around it.
///
/// Control characters can change a terminal. Direction marks can make `exe.jpg` look like the end of
/// a name that really ends in `gpj.exe`.
pub fn is_misleading(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
        )
}

/// Turns a name from another device into one short line.
pub fn clean_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if is_misleading(character) {
                ' '
            } else {
                character
            }
        })
        .take(MAX_CHARACTERS)
        .collect();
    let cleaned = cleaned.trim();

    if cleaned.is_empty() {
        "Unknown device".to_owned()
    } else {
        cleaned.to_owned()
    }
}

/// Makes a longer text safe to print. Line breaks and tabs are kept.
pub fn clean_text(text: &str) -> String {
    text.chars()
        .map(|character| match character {
            '\n' | '\t' => character,
            character if is_misleading(character) => ' ',
            character => character,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_characters_that_change_a_terminal() {
        assert_eq!(clean_name("Phone\u{1b}[2J\n"), "Phone [2J");
        assert_eq!(clean_name("Phone\u{202e}enohP"), "Phone enohP");
    }

    #[test]
    fn keeps_line_breaks_in_a_text() {
        assert_eq!(clean_text("one\n\ttwo\u{1b}[2J"), "one\n\ttwo [2J");
    }

    #[test]
    fn keeps_normal_names() {
        assert_eq!(clean_name("Ponsel Bu Ani 📱"), "Ponsel Bu Ani 📱");
    }

    #[test]
    fn gives_empty_names_a_label() {
        assert_eq!(clean_name(" \n "), "Unknown device");
    }

    #[test]
    fn limits_the_length() {
        assert_eq!(clean_name(&"é".repeat(5000)).chars().count(), 100);
    }
}
