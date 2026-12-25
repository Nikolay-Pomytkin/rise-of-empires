//! Reading a file of the player's that this version can't read whole.
//!
//! Settings and saves are RON, a struct as `(name: value, other: value)`,
//! and reading one is all or nothing: a single value this version doesn't
//! know, because another version wrote it or the file was cut short, and
//! nothing of it is read. [`fields`] takes such a text apart, so that
//! whoever reads it can keep everything else.

/// The fields of a struct's text, by name, each with its value as written.
/// A text cut short gives those it has whole. `None` if it isn't a struct
/// with named fields at all.
pub fn fields(text: &str) -> Option<Vec<(&str, &str)>> {
    let inside = text.trim_start().strip_prefix('(')?;
    let mut found = Vec::new();
    // Where the field being read begins, and its value.
    let (mut start, mut value) = (0, None);
    let mut depth = 0;
    let mut chars = inside.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => {
                // To the end of the string, past anything escaped in it.
                while let Some((_, c)) = chars.next() {
                    match c {
                        '\\' => drop(chars.next()),
                        '"' => break,
                        _ => {}
                    }
                }
            }
            '(' | '[' | '{' => depth += 1,
            ':' if depth == 0 && value.is_none() => value = Some(at + 1),
            ',' | ')' if depth == 0 => {
                if let Some(value) = value.take() {
                    let name = inside[start..value - 1].trim();
                    found.push((name, inside[value..at].trim()));
                }
                if c == ')' {
                    return Some(found);
                }
                start = at + 1;
            }
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    (!found.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_struct_comes_apart_at_its_own_commas() {
        let text = r#"(
            name: "Ada, the \"Great\" (1:0)",
            setup: (map: Islands, rulers: [Some((empire: "a", leader: "b"))]),
            keys: { "a": 1, "b": 2 },
            on: true,
        )"#;
        let found = fields(text).expect("a struct");
        let names: Vec<&str> = found.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["name", "setup", "keys", "on"]);
        assert_eq!(found[0].1, r#""Ada, the \"Great\" (1:0)""#);
        assert!(found[1].1.ends_with(r#"leader: "b"))])"#));
        assert_eq!(found[3].1, "true");
        // As the game writes it, on one line and with no comma at the end.
        assert_eq!(
            fields("(a:1,b:(c:2))"),
            Some(vec![("a", "1"), ("b", "(c:2)")])
        );
        assert_eq!(fields("()"), Some(vec![]));
    }

    #[test]
    fn a_text_cut_short_gives_what_it_has_whole() {
        let whole = r#"(a: 1, b: "x, y", c: [1, 2], d: 4)"#;
        let names = |text| {
            fields(text).map(|found| found.iter().map(|(name, _)| *name).collect::<String>())
        };
        assert_eq!(names(whole).as_deref(), Some("abcd"));
        for (cut, left) in [(8, "a"), (12, "a"), (24, "ab"), (33, "abc")] {
            assert_eq!(names(&whole[..cut]).as_deref(), Some(left), "cut at {cut}");
        }
        for other in ["", "nothing", "(", "(a: 1", "\u{0}\u{0}", "[1, 2]"] {
            assert_eq!(fields(other), None, "{other:?}");
        }
    }
}
