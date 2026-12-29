//! Argon2id, then encrypted with a key that is not in the database. A stolen database alone cannot be cracked.

use std::{sync::Arc, time::Duration};

use argon2::{
    Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version,
    password_hash::phc::PasswordHash,
};
use tokio::{sync::Semaphore, time::timeout};
use uuid::Uuid;
use zeroize::Zeroizing;

use super::cipher::Cipher;
use crate::{config::Key, error::Error, modules::auth::domain::token::Token};

const PASSES: u32 = 2;
const LANES: u32 = 1;
/// Longer waits only help an attacker fill the queue.
const PATIENCE: Duration = Duration::from_secs(8);
const WAITING_PER_SLOT: usize = 16;

/// What `password_credentials` and `registrations` hold.
#[derive(Clone, sqlx::FromRow)]
pub struct StoredHash {
    pub encrypted_hash: Vec<u8>,
    pub key_id: String,
}

pub struct Verdict {
    pub right: bool,
    /// Made with an older key or weaker settings, so it should be hashed again.
    pub outdated: bool,
}

pub struct Hasher {
    argon: Argon2<'static>,
    current: Cipher,
    old: Option<Cipher>,
    slots: Arc<Semaphore>,
    queue: Semaphore,
    /// Checked when there is no account, so an unknown address takes as long as a known one.
    nobody: Zeroizing<String>,
}

impl Hasher {
    pub fn new(
        key: &Key,
        old_key: Option<&Key>,
        memory_mib: u32,
        slots: usize,
    ) -> Result<Self, Error> {
        let params =
            Params::new(memory_mib * 1024, PASSES, LANES, None).map_err(|_| Error::Internal)?;
        let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
        let nobody = Zeroizing::new(hash(&argon, &Token::random()?.text())?);
        Ok(Self {
            argon,
            current: Cipher::new(key),
            old: old_key.map(Cipher::new),
            slots: Arc::new(Semaphore::new(slots)),
            queue: Semaphore::new(slots * WAITING_PER_SLOT),
            nobody,
        })
    }

    /// Hashing takes real memory, so only a fixed number runs at once and only a few may wait.
    /// The slot moves into the thread: a client that hangs up cannot free it while the memory is still in use.
    async fn in_slot<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Result<T, Error> {
        let place = self.queue.try_acquire().map_err(|_| Error::Unavailable)?;
        let slot = timeout(PATIENCE, self.slots.clone().acquire_owned())
            .await
            .map_err(|_| Error::Unavailable)?
            .map_err(|_| Error::Internal)?;
        drop(place);
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            work()
        })
        .await
        .map_err(|_| Error::Internal)
    }

    pub async fn hash(
        &self,
        password: Zeroizing<String>,
        owner: Uuid,
    ) -> Result<StoredHash, Error> {
        let argon = self.argon.clone();
        let text = Zeroizing::new(self.in_slot(move || hash(&argon, &password)).await??);
        Ok(StoredHash {
            encrypted_hash: self.current.seal(text.as_bytes(), owner)?,
            key_id: self.current.id.clone(),
        })
    }

    /// Takes the same time with and without an account.
    pub async fn verify(
        &self,
        password: Zeroizing<String>,
        account: Option<(Uuid, &StoredHash)>,
    ) -> Result<Verdict, Error> {
        let opened = account.and_then(|(owner, stored)| {
            let cipher = [Some(&self.current), self.old.as_ref()]
                .into_iter()
                .flatten()
                .find(|cipher| cipher.id == stored.key_id);
            let text = cipher
                .and_then(|cipher| cipher.open(&stored.encrypted_hash, owner))
                .and_then(|bytes| std::str::from_utf8(&bytes).ok().map(str::to_owned))
                .map(Zeroizing::new);
            if text.is_none() {
                tracing::error!(
                    key_id = stored.key_id,
                    "A password hash cannot be opened with the keys in use"
                );
            }
            text
        });
        let known = opened.is_some();
        let text = opened.unwrap_or_else(|| self.nobody.clone());
        let old_key = account.is_some_and(|(_, stored)| stored.key_id != self.current.id);
        let argon = self.argon.clone();
        self.in_slot(move || {
            let parsed = PasswordHash::new(&text).map_err(|_| Error::Internal)?;
            let right = argon.verify_password(password.as_bytes(), &parsed).is_ok() && known;
            let weaker = Params::try_from(&parsed).map_or(true, |params| {
                params.m_cost() < argon.params().m_cost()
                    || params.t_cost() < argon.params().t_cost()
            });
            Ok(Verdict {
                right,
                outdated: old_key || weaker,
            })
        })
        .await?
    }
}

fn hash(argon: &Argon2, password: &str) -> Result<String, Error> {
    argon
        .hash_password(password.as_bytes())
        .map(|hash| hash.to_string())
        .map_err(|_| Error::Internal)
}

#[cfg(test)]
mod tests {
    use secrecy::SecretBox;

    use super::*;

    fn key(byte: u8) -> Key {
        SecretBox::new(Box::new([byte; 32]))
    }

    fn password(text: &str) -> Zeroizing<String> {
        Zeroizing::new(text.to_owned())
    }

    #[tokio::test]
    async fn right_wrong_unknown_and_moved() {
        let hasher = Hasher::new(&key(1), None, 1, 2).unwrap();
        let (owner, thief) = (Uuid::now_v7(), Uuid::now_v7());
        let stored = hasher.hash(password("velvet anchor"), owner).await.unwrap();
        assert!(!String::from_utf8_lossy(&stored.encrypted_hash).contains("argon2"));

        let right =
            async |text: &str, account| hasher.verify(password(text), account).await.unwrap().right;
        assert!(right("velvet anchor", Some((owner, &stored))).await);
        assert!(!right("velvet anchor!", Some((owner, &stored))).await);
        assert!(!right("velvet anchor", Some((thief, &stored))).await);
        assert!(!right("velvet anchor", None).await);
    }

    #[tokio::test]
    async fn a_new_key_or_stronger_settings_ask_for_a_new_hash() {
        let owner = Uuid::now_v7();
        let stored = Hasher::new(&key(1), None, 1, 1)
            .unwrap()
            .hash(password("velvet"), owner)
            .await
            .unwrap();
        let check = async |hasher: Hasher| {
            hasher
                .verify(password("velvet"), Some((owner, &stored)))
                .await
                .unwrap()
        };

        let same = check(Hasher::new(&key(1), None, 1, 1).unwrap()).await;
        assert!(same.right && !same.outdated);
        let moved = check(Hasher::new(&key(2), Some(&key(1)), 1, 1).unwrap()).await;
        assert!(moved.right && moved.outdated);
        let stronger = check(Hasher::new(&key(1), None, 2, 1).unwrap()).await;
        assert!(stronger.right && stronger.outdated);
        assert!(!check(Hasher::new(&key(2), None, 1, 1).unwrap()).await.right);
    }

    #[tokio::test]
    async fn disconnect_frees_no_slot_early() {
        let hasher = Hasher::new(&key(1), None, 1, 1).unwrap();
        let (tell, wait) = std::sync::mpsc::channel::<()>();
        // The caller gives up at once, while the work goes on.
        let gone = timeout(
            Duration::from_millis(50),
            hasher.in_slot(move || wait.recv().ok()),
        )
        .await;
        assert!(gone.is_err());
        assert_eq!(hasher.slots.available_permits(), 0);
        tell.send(()).unwrap();
        hasher.in_slot(|| ()).await.unwrap();
    }

    #[tokio::test]
    async fn a_full_queue_refuses_instead_of_growing() {
        let hasher = Hasher::new(&key(1), None, 1, 1).unwrap();
        let places = hasher
            .queue
            .try_acquire_many(WAITING_PER_SLOT as u32)
            .unwrap();
        assert!(matches!(
            hasher.in_slot(|| ()).await,
            Err(Error::Unavailable)
        ));
        drop(places);
        assert!(hasher.in_slot(|| ()).await.is_ok());
    }
}
