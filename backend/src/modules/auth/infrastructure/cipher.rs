//! Encrypts what must be readable again, with a key that is not in the database.

use chacha20poly1305::{
    KeyInit, XChaCha20Poly1305, XNonce,
    aead::{Aead, Payload},
};
use secrecy::ExposeSecret;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::{config::Key, error::Error, modules::auth::domain::token::fill_random};

const NONCE: usize = 24;

pub struct Cipher {
    /// Says which key was used, so keys can change. It gives nothing about the key away.
    pub id: String,
    cipher: XChaCha20Poly1305,
}

impl Cipher {
    pub fn new(key: &Key) -> Self {
        let digest = Sha256::digest(key.expose_secret());
        Self {
            id: digest
                .iter()
                .take(4)
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            cipher: XChaCha20Poly1305::new(key.expose_secret().into()),
        }
    }

    /// `owner` is bound in, so a value copied to another account does not open there.
    pub fn seal(&self, secret: &[u8], owner: Uuid) -> Result<Vec<u8>, Error> {
        let mut nonce = [0; NONCE];
        fill_random(&mut nonce)?;
        let payload = Payload {
            msg: secret,
            aad: owner.as_bytes(),
        };
        let sealed = self
            .cipher
            .encrypt(&XNonce::from(nonce), payload)
            .map_err(|_| Error::Internal)?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    pub fn open(&self, sealed: &[u8], owner: Uuid) -> Option<Zeroizing<Vec<u8>>> {
        let (nonce, sealed) = sealed.split_first_chunk::<NONCE>()?;
        let payload = Payload {
            msg: sealed,
            aad: owner.as_bytes(),
        };
        self.cipher
            .decrypt(&XNonce::from(*nonce), payload)
            .ok()
            .map(Zeroizing::new)
    }
}
