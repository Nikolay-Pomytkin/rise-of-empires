//! Chat between the players in a lobby and its match.

use shared::PlayerId;

/// Who a line of chat is from when the server itself says it, such as that
/// it is about to stop. No seat has this number.
pub const SERVER: PlayerId = PlayerId(0);

/// Most characters in a line of chat. A server cuts longer ones short.
pub const MAX_CHAT_CHARS: usize = 200;

/// A line of chat as it will be shown: no control characters (line breaks
/// included), no surrounding space, at most [`MAX_CHAT_CHARS`] characters.
/// `None` if nothing is left. The server applies it to every line it passes
/// on; a client may apply it first to see what will be sent.
pub fn clean_chat(text: &str) -> Option<String> {
    let visible: String = text
        .chars()
        .filter(|c| !c.is_control())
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
        // Cut to the limit in characters, not bytes, after leading space.
        let long = format!("   {}", "é".repeat(500));
        assert_eq!(clean_chat(&long), Some("é".repeat(MAX_CHAT_CHARS)));
    }
}
