//! Tokens that we sign instead of storing them: three IDs, and the moment they end.
//! What such a token opens is checked again at every use.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{config::Key, keyed};

const BODY: usize = 56;

/// Where a token counts. The start tells people what it is. The purpose is part of the signature,
/// so a token of one kind never works as another, whatever its start says.
pub struct Sort {
    pub start: &'static str,
    pub purpose: &'static str,
}

pub fn text(key: &Key, sort: &Sort, ids: [Uuid; 3], ends_at: OffsetDateTime) -> String {
    let mut bytes = Vec::with_capacity(BODY + 32);
    for id in ids {
        bytes.extend_from_slice(id.as_bytes());
    }
    bytes.extend_from_slice(&ends_at.unix_timestamp().to_be_bytes());
    let seal = keyed::hash(key, sort.purpose, &bytes);
    bytes.extend_from_slice(&seal);
    format!("{}{}", sort.start, URL_SAFE_NO_PAD.encode(bytes))
}

/// `None` for one that we did not sign, and for one whose time is over.
pub fn parse(key: &Key, sort: &Sort, text: &str) -> Option<([Uuid; 3], OffsetDateTime)> {
    let bytes = URL_SAFE_NO_PAD
        .decode(text.strip_prefix(sort.start)?)
        .ok()?;
    let (body, seal) = bytes.split_at_checked(BODY)?;
    if !keyed::matches(key, sort.purpose, body, seal) {
        return None;
    }
    let id = |from: usize| Uuid::from_slice(body.get(from..from + 16)?).ok();
    let ends_at = i64::from_be_bytes(body.get(48..)?.try_into().ok()?);
    let ends_at = OffsetDateTime::from_unix_timestamp(ends_at).ok()?;
    (ends_at > OffsetDateTime::now_utc()).then_some(([id(0)?, id(16)?, id(32)?], ends_at))
}

#[cfg(test)]
mod tests {
    use secrecy::SecretBox;
    use time::Duration;

    use super::*;

    const ONE: Sort = Sort {
        start: "rw_one_",
        purpose: "one",
    };

    #[test]
    fn a_token_of_one_sort_never_works_as_another() {
        let key: Key = SecretBox::new(Box::new([1; 32]));
        let ids = [1, 2, 3].map(Uuid::from_u128);
        let soon = OffsetDateTime::now_utc() + Duration::minutes(1);
        let made = text(&key, &ONE, ids, soon);
        assert_eq!(parse(&key, &ONE, &made).map(|(ids, _)| ids), Some(ids));
        // The same start with another purpose, and the other way round.
        for (start, purpose) in [("rw_one_", "two"), ("rw_two_", "one"), ("rw_two_", "two")] {
            let other = Sort { start, purpose };
            assert!(parse(&key, &other, &made).is_none());
            let renamed = made.replacen(ONE.start, start, 1);
            assert_eq!(
                parse(&key, &other, &renamed).is_some(),
                purpose == ONE.purpose
            );
        }
        let past = OffsetDateTime::now_utc() - Duration::seconds(1);
        assert!(parse(&key, &ONE, &text(&key, &ONE, ids, past)).is_none());
        assert!(parse(&key, &ONE, &format!("{made}AAAA")).is_none());
    }
}
