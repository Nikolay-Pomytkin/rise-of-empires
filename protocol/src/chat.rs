//! Chat between the players in a lobby and its match.

use shared::PlayerId;

/// Who a line of chat is from when the server itself says it, such as that
/// it is about to stop. No seat has this number.
pub const SERVER: PlayerId = PlayerId(0);

/// Most characters in a line of chat. A server cuts longer ones short.
pub const MAX_CHAT_CHARS: usize = 200;

/// Whether `c` shows as itself in a line of text: not a control character
/// (line breaks included), and none of those that are not seen, or that turn
/// the letters after them round.
pub fn is_shown(c: char) -> bool {
    !c.is_control()
        && !matches!(c,
            // Soft hyphen, joiners and marks of no width.
            '\u{ad}' | '\u{34f}' | '\u{61c}' | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            // Line and paragraph separators, and which way text runs.
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
            // Letters that are blank.
            | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{2800}'
            | '\u{3164}' | '\u{ffa0}'
            // Variation selectors, the byte order mark, notes and tags.
            | '\u{fe00}'..='\u{fe0f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}')
}

/// A line of chat as it will be shown: only what [`is_shown`], no
/// surrounding space, at most [`MAX_CHAT_CHARS`] characters.
/// `None` if nothing is left. The server applies it to every line it passes
/// on; a client may apply it first to see what will be sent.
pub fn clean_chat(text: &str) -> Option<String> {
    let visible: String = text
        .chars()
        .filter(|c| is_shown(*c))
        .skip_while(|c| c.is_whitespace())
        .take(MAX_CHAT_CHARS)
        .collect();
    let line = visible.trim_end();
    (!line.is_empty()).then(|| line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_is_cleaned() {
        assert_eq!(clean_chat("  gg wp \n"), Some("gg wp".to_owned()));
        assert_eq!(clean_chat("a\u{7}b\tc"), Some("abc".to_owned()));
        assert_eq!(clean_chat(" \t\r\n "), None);
        assert_eq!(clean_chat(""), None);
        // What isn't seen is left out, and so is what turns text round.
        assert_eq!(
            clean_chat("a\u{200b}b\u{202e}c\u{2028}d"),
            Some("abcd".to_owned())
        );
        assert_eq!(clean_chat("\u{3164}\u{feff}\u{2800}"), None);
        // Letters of any script are.
        for line in ["Zoë", "Иван", "你好", "かな", "한글", "سلام", "¿qué?", "👍"]
        {
            assert_eq!(clean_chat(line).as_deref(), Some(line));
        }
        // Cut to the limit in characters, not bytes, after leading space.
        let long = format!("   {}", "é".repeat(500));
        assert_eq!(clean_chat(&long), Some("é".repeat(MAX_CHAT_CHARS)));
    }
}
