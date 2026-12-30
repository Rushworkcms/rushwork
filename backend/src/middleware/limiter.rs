//! Counts requests in fixed time windows. Shared through Redis, and counted in this process while Redis is away.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use redis::aio::ConnectionManager;
use tokio::time::timeout;

use crate::{App, error::Error, keyed, middleware::client::Client};

pub const MINUTE: Duration = Duration::from_secs(60);
pub const HOUR: Duration = Duration::from_secs(60 * 60);
pub const DAY: Duration = Duration::from_secs(24 * 60 * 60);

const PATIENCE: Duration = Duration::from_millis(500);
/// Keeps a flood from filling the memory.
const MAX_KEYS: usize = 50_000;

pub struct Limiter {
    redis: Option<ConnectionManager>,
    here: Mutex<HashMap<String, (u32, Instant)>>,
}

impl Limiter {
    pub fn new(redis: Option<ConnectionManager>) -> Self {
        Self {
            redis,
            here: Mutex::default(),
        }
    }

    /// Counts this request and returns its place in the window. The error holds the seconds until the window ends.
    async fn count(&self, key: String, most: u32, window: Duration) -> Result<u32, u64> {
        let (count, left) = match self.shared(&key, window).await {
            Some(answer) => answer,
            None => self.alone(key, window),
        };
        if count > most {
            Err(left.max(1))
        } else {
            Ok(count)
        }
    }

    async fn shared(&self, key: &str, window: Duration) -> Option<(u32, u64)> {
        let mut redis = self.redis.clone()?;
        let mut commands = redis::pipe();
        commands.atomic();
        commands
            .cmd("SET")
            .arg(key)
            .arg(0)
            .arg("EX")
            .arg(window.as_secs())
            .arg("NX")
            .ignore();
        commands.cmd("INCR").arg(key);
        commands.cmd("TTL").arg(key);
        match timeout(PATIENCE, commands.query_async::<(u32, i64)>(&mut redis)).await {
            Ok(Ok((count, left))) => Some((count, left.max(0).unsigned_abs())),
            _ => {
                tracing::warn!("Redis did not answer. Limits count in this process only");
                None
            }
        }
    }

    fn alone(&self, key: String, window: Duration) -> (u32, u64) {
        let now = Instant::now();
        let mut here = self.here.lock().unwrap_or_else(PoisonError::into_inner);
        if here.len() >= MAX_KEYS && !here.contains_key(&key) {
            here.retain(|_, (_, ends)| *ends > now);
            if here.len() >= MAX_KEYS {
                let first = here
                    .iter()
                    .min_by_key(|(_, (_, ends))| *ends)
                    .map(|(key, _)| key.clone());
                first.and_then(|key| here.remove(&key));
            }
        }
        let entry = here.entry(key).or_insert((0, now + window));
        if entry.1 <= now {
            *entry = (0, now + window);
        }
        entry.0 = entry.0.saturating_add(1);
        (entry.0, entry.1.duration_since(now).as_secs())
    }
}

impl App {
    /// Refuses with 429 and the time to wait. Use it for limits that say nothing about an account.
    pub async fn limit(
        &self,
        name: &'static str,
        who: &str,
        most: u32,
        window: Duration,
    ) -> Result<(), Error> {
        self.within(name, who, most, window)
            .await
            .map_err(Error::TooMany)?;
        Ok(())
    }

    pub async fn limit_network(
        &self,
        name: &'static str,
        client: &Client,
        most: u32,
        window: Duration,
    ) -> Result<(), Error> {
        self.limit(name, &client.network().to_string(), most, window)
            .await
    }

    /// For limits that must stay silent, because a different answer would show that an account exists.
    /// `who` is hashed with the signing key, so Redis never holds an address.
    pub async fn within(
        &self,
        name: &'static str,
        who: &str,
        most: u32,
        window: Duration,
    ) -> Result<u32, u64> {
        let hash = keyed::hash(&self.settings.signing_key, "limit", who.as_bytes());
        let key = format!("limit:{name}:{}", URL_SAFE_NO_PAD.encode(hash));
        self.limiter.count(key, most, window).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn counts_each_key_alone_and_starts_again_after_the_window() {
        let limiter = Limiter::new(None);
        let window = Duration::from_millis(80);
        for _ in 0..3 {
            assert!(limiter.count("a".into(), 3, window).await.is_ok());
        }
        assert_eq!(limiter.count("a".into(), 3, window).await, Err(1));
        assert!(limiter.count("b".into(), 3, window).await.is_ok());
        tokio::time::sleep(window).await;
        assert!(limiter.count("a".into(), 3, window).await.is_ok());
    }

    #[test]
    fn a_flood_of_keys_stays_within_the_memory_limit() {
        let limiter = Limiter::new(None);
        for index in 0..MAX_KEYS + 20 {
            limiter.alone(index.to_string(), HOUR);
        }
        assert_eq!(limiter.here.lock().unwrap().len(), MAX_KEYS);
    }
}
