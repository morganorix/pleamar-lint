//! Quoting a text for the formats written by hand: JSON and TOML.

/// `text` between double quotes, with the escapes that JSON strings and TOML basic strings share:
/// quote, backslash and control characters; the rest is kept.
#[must_use]
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for character in text.chars() {
        match character {
            '"' => out += "\\\"",
            '\\' => out += "\\\\",
            '\n' => out += "\\n",
            '\r' => out += "\\r",
            '\t' => out += "\\t",
            other if other.is_control() => out.extend(format!("\\u{:04X}", u32::from(other)).chars()),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_character_is_escaped_and_accents_are_kept() {
        assert_eq!(quoted("é\u{0}\u{8}\u{1f} \u{7f}"), "\"é\\u0000\\u0008\\u001F \\u007F\"");
        assert_eq!(quoted("a\"b\\c\nd\re\tf"), "\"a\\\"b\\\\c\\nd\\re\\tf\"");
    }

    #[test]
    fn toml_reads_back_every_control_character() {
        let all: String = (0..=0xA0).filter_map(char::from_u32).collect();
        let table: toml::Table = format!("value = {}", quoted(&all)).parse().unwrap();
        assert_eq!(table["value"].as_str(), Some(all.as_str()));
    }
}
