//! Text on its way to a terminal. A file name, an argument or a message of FFmpeg can hold
//! control characters, and a terminal acts on them: it moves the cursor, erases a line, sets the
//! window title or hides what follows. The reason for no verdict, a refusal of the arguments and
//! the progress line show such a character as its escape, `\u{1b}` for the escape character, so
//! the terminal shows what was printed. Why:
//! `docs/adr/0335-messages-printed-to-a-terminal-replace-control-characters.md`.

use std::borrow::Cow;

/// `text` with each control character written as its escape, the line feed too, so it prints
/// as one line.
#[must_use]
pub fn line(text: &str) -> Cow<'_, str> {
    if !text.chars().any(char::is_control) {
        return Cow::Borrowed(text);
    }
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if character.is_control() {
            escaped.extend(character.escape_default());
        } else {
            escaped.push(character);
        }
    }
    Cow::Owned(escaped)
}

#[cfg(test)]
mod tests {
    use super::line;

    #[test]
    fn control_characters_print_as_their_escapes() {
        assert_eq!(
            line("a\u{1b}]0;title\u{7}b\u{1b}[2K\rc\u{9b}8m\td\ne\u{7f}"),
            "a\\u{1b}]0;title\\u{7}b\\u{1b}[2K\\rc\\u{9b}8m\\td\\ne\\u{7f}"
        );
    }

    #[test]
    fn empty_text_and_text_of_control_characters_alone() {
        assert_eq!(line(""), "");
        assert_eq!(line("\n\u{1b}"), "\\n\\u{1b}");
    }

    #[test]
    fn text_without_control_characters_is_unchanged() {
        assert_eq!(
            line("caf\u{e9} \u{3042} 4:2:0, 100%"),
            "caf\u{e9} \u{3042} 4:2:0, 100%"
        );
    }
}
