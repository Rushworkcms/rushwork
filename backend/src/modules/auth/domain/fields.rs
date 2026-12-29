//! What people type, checked. Each problem is a short code that the Studio turns into words.

use lettre::Address;

#[derive(Clone, Debug)]
pub struct Email {
    /// As typed, for showing and sending.
    pub shown: String,
    /// For finding the account. One account per value.
    pub normalized: String,
}

impl Email {
    /// Letters outside ASCII are refused: many mail servers cannot deliver them, and lookalikes could imitate an address.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let text = text.trim();
        let full_domain = text.rsplit_once('@').is_some_and(|(_, domain)| {
            domain.contains('.')
                && !domain.starts_with('.')
                && !domain.ends_with('.')
                && !domain.starts_with('[')
        });
        if text.len() > 254 || !text.is_ascii() || !full_domain || text.parse::<Address>().is_err()
        {
            return Err("invalid_email");
        }
        Ok(Self {
            shown: text.to_owned(),
            normalized: text.to_ascii_lowercase(),
        })
    }
}

pub fn name(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    // These marks can turn the text around them and make a name look like something else.
    let turns_text = |letter| matches!(letter, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}');
    match text.chars().count() {
        0 => Err("required"),
        81.. => Err("too_long"),
        _ if text
            .chars()
            .any(|letter| letter.is_control() || turns_text(letter)) =>
        {
            Err("invalid_name")
        }
        _ => Ok(text.to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emails() {
        let email = Email::parse(" You@Example.COM ").unwrap();
        assert_eq!(
            (email.shown.as_str(), email.normalized.as_str()),
            ("You@Example.COM", "you@example.com")
        );
        for wrong in [
            "",
            "you",
            "you@example",
            "you@.com",
            "a b@example.com",
            "you@[127.0.0.1]",
            "yоu@example.com",
            "a@b.com\r\nBcc: c@d.com",
            "a@b.com,c@d.com",
        ] {
            assert!(Email::parse(wrong).is_err(), "{wrong}");
        }
        assert!(Email::parse(&format!("{}@example.com", "a".repeat(260))).is_err());
    }

    #[test]
    fn names() {
        assert_eq!(name(" Zoë 李 ").unwrap(), "Zoë 李");
        for wrong in ["", "  ", "a\nb", "a\u{202E}b", &"a".repeat(81)] {
            assert!(name(wrong).is_err(), "{wrong:?}");
        }
    }
}
