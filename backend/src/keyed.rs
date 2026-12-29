use hmac::{Hmac, KeyInit, Mac};
use secrecy::ExposeSecret;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::config::Key;

type HmacSha256 = Hmac<Sha256>;

fn start<const N: usize>(key: &[u8; N]) -> HmacSha256 {
    // HMAC fills a short key up with zeros itself. Doing it here leaves no error to handle.
    let mut block = Zeroizing::new([0; 64]);
    for (place, byte) in block.iter_mut().zip(key) {
        *place = *byte;
    }
    <HmacSha256 as KeyInit>::new((&*block).into())
}

fn mac(key: &Key, purpose: &str, value: &[u8]) -> HmacSha256 {
    let mut mac = start(key.expose_secret());
    mac.update(purpose.as_bytes());
    mac.update(&[0]);
    mac.update(value);
    mac
}

/// A hash that nobody can repeat without the key. `purpose` keeps two uses of one key apart.
pub fn hash(key: &Key, purpose: &'static str, value: &[u8]) -> [u8; 32] {
    mac(key, purpose, value).finalize().into_bytes().into()
}

/// Compares in constant time.
pub fn matches(key: &Key, purpose: &'static str, value: &[u8], found: &[u8]) -> bool {
    mac(key, purpose, value).verify_slice(found).is_ok()
}

/// HMAC-SHA256 as others compute it, for signatures that they check.
pub fn plain<const N: usize>(key: &[u8; N], value: &[u8]) -> [u8; 32] {
    const { assert!(N <= 64) };
    let mut mac = start(key);
    mac.update(value);
    mac.finalize().into_bytes().into()
}
