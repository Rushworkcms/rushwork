//! Codes that people copy by hand: the setup code and the recovery codes.

use sha2::{Digest, Sha256};

use super::token::fill_random;
use crate::error::Error;

/// No 0, 1, I or O, because people type this by hand.
const LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// 100 random bits, written as XXXXX-XXXXX-XXXXX-XXXXX.
pub fn setup() -> Result<String, Error> {
    random::<20>(5)
}

/// 120 random bits, written as XXXX-XXXX-XXXX-XXXX-XXXX-XXXX.
pub fn recovery() -> Result<String, Error> {
    random::<24>(4)
}

fn random<const LENGTH: usize>(group: usize) -> Result<String, Error> {
    let mut bytes = [0; LENGTH];
    fill_random(&mut bytes)?;
    let mut code = String::with_capacity(LENGTH * 2);
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 && index % group == 0 {
            code.push('-');
        }
        // 32 letters divide 256 evenly, so each one is equally likely.
        code.extend(
            LETTERS
                .get(usize::from(byte % 32))
                .map(|letter| char::from(*letter)),
        );
    }
    Ok(code)
}

/// Spaces, dashes and small letters do not matter when it is typed.
pub fn hash(typed: &str) -> [u8; 32] {
    let clean: String = typed
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|letter| letter.to_ascii_uppercase())
        .collect();
    Sha256::digest(clean).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forgives_how_it_is_typed() {
        for (code, length) in [(setup().unwrap(), 23), (recovery().unwrap(), 29)] {
            assert_eq!(code.len(), length);
            assert_eq!(
                hash(&code),
                hash(&format!(" {} ", code.to_lowercase().replace('-', " ")))
            );
        }
        assert_ne!(hash(&recovery().unwrap()), hash(&recovery().unwrap()));
    }
}
