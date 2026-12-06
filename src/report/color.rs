//! ANSI colours, written the way the Rainbow gem writes them.
//!
//! ref: rainbow/string_utils.rb#wrap_with_sgr, rainbow/color.rb

/// The colours the reports use, as SGR codes.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Color {
    Red = 31,
    Green = 32,
    Yellow = 33,
    Cyan = 36,
}

/// `Rainbow(text).color` when Rainbow is enabled, `text` when it is not.
pub(crate) fn paint(text: &str, color: Color, enabled: bool) -> String {
    if enabled {
        format!("\x1b[{}m{text}\x1b[0m", color as u8)
    } else {
        text.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_in_sgr_codes_only_when_enabled() {
        assert_eq!(paint("S", Color::Red, true), "\x1b[31mS\x1b[0m");
        assert_eq!(paint("S", Color::Red, false), "S");
        // The reset goes after a trailing newline, as in the total line.
        assert_eq!(
            paint("4 total warnings\n", Color::Red, true),
            "\x1b[31m4 total warnings\n\x1b[0m"
        );
    }
}
