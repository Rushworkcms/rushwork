pub mod config;
pub mod database;
pub mod error;
pub mod form;
pub mod keyed;
pub mod middleware;
pub mod modules;
pub mod outgoing;
pub mod routes;
pub mod server;
mod signed;
pub mod storage;
pub mod workers;

use std::sync::Arc;

use anyhow::Context;
use redis::aio::ConnectionManager;
use sqlx::PgPool;

use config::Settings;
use middleware::limiter::Limiter;
use modules::{
    auth::infrastructure::{
        cipher::Cipher, hasher::Hasher, leak_check::LeakCheck, providers::Providers,
    },
    usage::requests::Counter,
};
use storage::Storage;
use url::Host;
use webauthn_rs::{Webauthn, WebauthnBuilder};

#[derive(Clone)]
pub struct App {
    pub database: PgPool,
    /// Only for what websites read.
    pub delivery: PgPool,
    /// Limits only. Losing it must never lose data or stop a sign-in.
    pub redis: Option<ConnectionManager>,
    pub settings: Arc<Settings>,
    pub hasher: Arc<Hasher>,
    /// For the secrets of authenticator apps only.
    pub two_step: Arc<Cipher>,
    pub leaks: Arc<LeakCheck>,
    /// Google, Microsoft and GitHub, as far as this server uses them.
    pub providers: Arc<Providers>,
    /// `None` when the public address is a number. Browsers bind a passkey to a name.
    pub passkeys: Option<Arc<Webauthn>>,
    pub limiter: Arc<Limiter>,
    /// What websites asked since it was last saved.
    pub requests: Arc<Counter>,
    /// `None` until the person who runs the server has set one up. Then there are no uploads.
    pub storage: Option<Arc<Storage>>,
}

impl App {
    pub fn new(
        mut settings: Settings,
        database: PgPool,
        delivery: PgPool,
        redis: Option<ConnectionManager>,
    ) -> anyhow::Result<Self> {
        let storage = settings.storage.take().map(Storage::new).transpose()?;
        Ok(Self {
            storage: storage.map(Arc::new),
            database,
            delivery,
            hasher: Arc::new(
                Hasher::new(
                    &settings.password_key,
                    settings.password_key_old.as_ref(),
                    settings.password_memory_mib,
                    settings.password_slots,
                )
                .ok()
                .context("Cannot prepare password hashing")?,
            ),
            two_step: Arc::new(Cipher::new(&settings.two_step_key)),
            leaks: Arc::new(LeakCheck::new(settings.leak_check_url.clone())?),
            providers: Arc::new(Providers::new(&settings.providers)?),
            passkeys: passkeys(&settings)?.map(Arc::new),
            limiter: Arc::new(Limiter::new(redis.clone())),
            requests: Arc::default(),
            settings: Arc::new(settings),
            redis,
        })
    }
}

fn passkeys(settings: &Settings) -> anyhow::Result<Option<Webauthn>> {
    let Some(Host::Domain(name)) = settings.public_url.host() else {
        return Ok(None);
    };
    let built = WebauthnBuilder::new(name, &settings.public_url)
        .and_then(|builder| builder.rp_name("Rushwork").build());
    Ok(Some(built.context("Cannot prepare passkeys")?))
}
