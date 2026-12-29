//! The way to look at one draft on the real website: an address, and a signed token that lasts 10 minutes.
//! Nothing is stored for it. The project, the environment and the origin are checked again at every use.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use time::{Duration, OffsetDateTime};
use url::Url;
use uuid::Uuid;

use crate::{
    config::Key,
    error::Error,
    keyed,
    modules::projects::ids::{EntryId, EnvironmentId, ProjectId},
};

const START: &str = "rw_pre_";
const PURPOSE: &str = "preview";
const LIFE: Duration = Duration::minutes(10);
/// Three IDs and the moment it ends.
const BODY: usize = 56;

pub struct Token {
    pub project: ProjectId,
    pub environment: EnvironmentId,
    pub entry: EntryId,
    pub ends_at: OffsetDateTime,
}

impl Token {
    pub fn new(project: ProjectId, environment: EnvironmentId, entry: EntryId) -> Self {
        Self {
            project,
            environment,
            entry,
            ends_at: OffsetDateTime::now_utc() + LIFE,
        }
    }

    pub fn text(&self, key: &Key) -> String {
        let mut bytes = Vec::with_capacity(BODY + 32);
        for id in [self.project.0, self.environment.0, self.entry.0] {
            bytes.extend_from_slice(id.as_bytes());
        }
        bytes.extend_from_slice(&self.ends_at.unix_timestamp().to_be_bytes());
        let seal = keyed::hash(key, PURPOSE, &bytes);
        bytes.extend_from_slice(&seal);
        format!("{START}{}", URL_SAFE_NO_PAD.encode(bytes))
    }

    pub fn is_one(text: &str) -> bool {
        text.starts_with(START)
    }

    /// `None` for one that we did not sign, and for one whose time is over.
    pub fn parse(key: &Key, text: &str) -> Option<Self> {
        let bytes = URL_SAFE_NO_PAD.decode(text.strip_prefix(START)?).ok()?;
        let (body, seal) = bytes.split_at_checked(BODY)?;
        if !keyed::matches(key, PURPOSE, body, seal) {
            return None;
        }
        let id = |from: usize| Uuid::from_slice(body.get(from..from + 16)?).ok();
        let ends_at = i64::from_be_bytes(body.get(48..)?.try_into().ok()?);
        let token = Self {
            project: ProjectId(id(0)?),
            environment: EnvironmentId(id(16)?),
            entry: EntryId(id(32)?),
            ends_at: OffsetDateTime::from_unix_timestamp(ends_at).ok()?,
        };
        (token.ends_at > OffsetDateTime::now_utc()).then_some(token)
    }
}

/// A path on a website with `{slug}`, `{id}` and `{language}` in it.
pub fn path(text: &str) -> Result<String, &'static str> {
    if text.chars().count() > 200 {
        return Err("too_long");
    }
    let mut rest = text.to_owned();
    for name in ["{slug}", "{id}", "{language}"] {
        rest = rest.replace(name, "x");
    }
    let fits = rest.starts_with('/')
        && !rest.starts_with("//")
        && rest
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "/-_.~?=&%".contains(letter));
    fits.then(|| text.to_owned()).ok_or("invalid_path")
}

/// `None` when the path needs an address and the entry has none.
pub fn address(
    origin: &str,
    path: &str,
    entry: EntryId,
    language: &str,
    slug: Option<&str>,
) -> Result<Option<String>, Error> {
    if path.contains("{slug}") && slug.is_none() {
        return Ok(None);
    }
    let path = path
        .replace("{slug}", slug.unwrap_or_default())
        .replace("{id}", &entry.0.to_string())
        .replace("{language}", language);
    let url = Url::parse(&format!("{origin}{path}")).map_err(|_| Error::Internal)?;
    if url.origin().ascii_serialization() != origin {
        return Err(Error::Internal);
    }
    Ok(Some(url.into()))
}

#[cfg(test)]
mod tests {
    use secrecy::SecretBox;

    use super::*;

    #[test]
    fn a_token_opens_only_what_was_signed() {
        let key = |byte| -> Key { SecretBox::new(Box::new([byte; 32])) };
        let mut token = Token::new(ProjectId::new(), EnvironmentId::new(), EntryId::new());
        let text = token.text(&key(1));
        let read = Token::parse(&key(1), &text).unwrap();
        assert_eq!(read.entry, token.entry);
        assert_eq!(read.project, token.project);
        assert_eq!(read.environment, token.environment);

        assert!(Token::parse(&key(2), &text).is_none());
        for place in [START.len(), START.len() + 40, START.len() + 80] {
            let mut wrong = text.clone().into_bytes();
            wrong[place] = if wrong[place] == b'A' { b'B' } else { b'A' };
            let wrong = String::from_utf8(wrong).unwrap();
            assert!(Token::parse(&key(1), &wrong).is_none(), "{place}");
        }
        for wrong in ["", START, &text[..text.len() - 8], &text[4..]] {
            assert!(Token::parse(&key(1), wrong).is_none());
        }
        token.ends_at = OffsetDateTime::now_utc() - Duration::seconds(1);
        assert!(Token::parse(&key(1), &token.text(&key(1))).is_none());
    }

    #[test]
    fn a_path_stays_on_its_website() {
        for good in ["/", "/articles/{slug}", "/{language}/a?id={id}"] {
            assert!(path(good).is_ok(), "{good}");
        }
        for wrong in [
            "",
            "articles",
            "//evil.example",
            "/\\evil.example",
            "/{password}",
            "/a b",
            "/#x",
            "/@x",
        ] {
            assert!(path(wrong).is_err(), "{wrong}");
        }
        let entry = EntryId::new();
        let url = address(
            "https://a.example",
            "/x/{slug}",
            entry,
            "en",
            Some("über-uns"),
        );
        assert_eq!(url.unwrap().unwrap(), "https://a.example/x/%C3%BCber-uns");
        let none = address("https://a.example", "/x/{slug}", entry, "en", None);
        assert!(none.unwrap().is_none());
        assert!(address("https://a.example", ".evil.example/", entry, "en", None).is_err());
    }
}
