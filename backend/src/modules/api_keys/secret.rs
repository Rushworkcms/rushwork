//! `rw_sec_`, `rw_pub_` or `rw_app_`, 8 characters to find the row, 24 random ones, and 6 that catch typing mistakes.

use std::ops::Deref;

use secrecy::{ExposeSecret, SecretString};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use zeroize::Zeroizing;

use super::dto::Kind;
use crate::{error::Error, modules::auth::domain::token::fill_random};

const LETTERS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const FINDER: usize = 8;
const RANDOM: usize = 24;
const CHECK: usize = 6;

/// Letters that only their owner knows, with a start that says what they are for.
pub struct Code {
    pub finder: String,
    text: SecretString,
}

pub struct Key {
    pub kind: Kind,
    code: Code,
}

impl Deref for Key {
    type Target = Code;

    fn deref(&self) -> &Code {
        &self.code
    }
}

const fn start(kind: Kind) -> &'static str {
    match kind {
        Kind::Secret => "rw_sec_",
        Kind::Public => "rw_pub_",
    }
}

fn random_letters(count: usize) -> Result<Zeroizing<String>, Error> {
    let mut text = Zeroizing::new(String::with_capacity(count));
    let mut bytes = Zeroizing::new([0; 64]);
    while text.len() < count {
        fill_random(&mut *bytes)?;
        // Bytes from 248 on would make the first letters more likely, so they are skipped.
        let letters = bytes
            .iter()
            .filter(|byte| **byte < 248)
            .filter_map(|byte| LETTERS.get(usize::from(byte % 62)));
        let missing = count - text.len();
        text.extend(letters.take(missing).map(|letter| char::from(*letter)));
    }
    Ok(text)
}

fn check(text: &str) -> String {
    let hash = Sha256::digest(text.as_bytes());
    hash.iter()
        .take(CHECK)
        .filter_map(|byte| LETTERS.get(usize::from(byte % 62)))
        .map(|letter| char::from(*letter))
        .collect()
}

impl Code {
    pub fn random(start: &str) -> Result<Self, Error> {
        let finder = random_letters(FINDER)?.to_string();
        let mut text = Zeroizing::new(String::with_capacity(48));
        text.push_str(start);
        text.push_str(&finder);
        text.push_str(&random_letters(RANDOM)?);
        let check = check(&text);
        text.push_str(&check);
        Ok(Self {
            finder,
            text: text.as_str().into(),
        })
    }

    /// `None` for anything that was never one of ours, so it does not reach the database.
    pub fn parse(start: &str, text: &str) -> Option<Self> {
        let rest = text.strip_prefix(start)?;
        if rest.len() != FINDER + RANDOM + CHECK
            || !rest.bytes().all(|byte| byte.is_ascii_alphanumeric())
        {
            return None;
        }
        let (body, typed) = text.split_at_checked(text.len() - CHECK)?;
        (check(body) == typed).then(|| Self {
            finder: rest.chars().take(FINDER).collect(),
            text: text.into(),
        })
    }

    pub fn text(&self) -> String {
        self.text.expose_secret().to_owned()
    }

    /// A fast hash is enough for 142 random bits.
    pub fn hash(&self) -> [u8; 32] {
        Sha256::digest(self.text.expose_secret().as_bytes()).into()
    }

    pub fn matches(&self, hash: &[u8]) -> bool {
        self.hash().as_slice().ct_eq(hash).into()
    }
}

impl Key {
    pub fn random(kind: Kind) -> Result<Self, Error> {
        let code = Code::random(start(kind))?;
        Ok(Self { kind, code })
    }

    pub fn parse(text: &str) -> Option<Self> {
        [Kind::Secret, Kind::Public].into_iter().find_map(|kind| {
            let code = Code::parse(start(kind), text)?;
            Some(Self { kind, code })
        })
    }
}

/// What lists show of a key.
pub fn shown(kind: Kind, finder: &str) -> String {
    format!("{}{finder}...", start(kind))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_survives_the_trip_and_a_typing_mistake_is_noticed() {
        for kind in [Kind::Secret, Kind::Public] {
            let key = Key::random(kind).unwrap();
            let text = key.text();
            assert_eq!(text.len(), 7 + FINDER + RANDOM + CHECK);
            let read = Key::parse(&text).unwrap();
            assert_eq!((read.kind, &read.finder), (kind, &key.finder));
            assert!(read.matches(&key.hash()));
            assert!(!Key::random(kind).unwrap().matches(&key.hash()));

            let last = if text.ends_with('a') { "b" } else { "a" };
            let wrong = format!("{}{last}", &text[..text.len() - 1]);
            for wrong in [
                wrong.as_str(),
                "",
                "rw_sec_",
                &text[1..],
                &format!("{text}a"),
            ] {
                assert!(Key::parse(wrong).is_none(), "{wrong}");
            }
        }
        assert!(Key::parse(&"é".repeat(24)).is_none());
    }
}
