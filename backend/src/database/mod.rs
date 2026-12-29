use std::{collections::HashSet, str::FromStr, time::Duration};

use anyhow::{Context, ensure};
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use secrecy::{ExposeSecret, SecretString};
use sqlx::{
    PgPool,
    migrate::Migrator,
    postgres::{PgConnectOptions, PgPoolOptions},
};

/// 18.7 and 18.6 closed ways around row security, so an older one could show the rows of other projects.
const OLDEST_POSTGRES: i32 = 180_007;

pub static MIGRATIONS: Migrator = sqlx::migrate!();

fn options(url: &SecretString) -> anyhow::Result<PgConnectOptions> {
    // The parser's own error can repeat parts of the address, so it is left out.
    PgConnectOptions::from_str(url.expose_secret())
        .ok()
        .context("The database address is not valid")
        .map(|options| options.application_name("rushwork"))
}

pub async fn connect(url: &SecretString) -> anyhow::Result<PgPool> {
    let options = options(url)?.options([
        ("statement_timeout", "5s"),
        ("lock_timeout", "3s"),
        ("idle_in_transaction_session_timeout", "10s"),
    ]);
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(options)
        .await
        .context("Cannot connect to PostgreSQL")?;
    check_postgres(&pool).await?;
    check_role(&pool).await?;
    check_version(&pool).await?;
    Ok(pool)
}

/// For everything that websites read.
pub async fn connect_delivery(url: &SecretString) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .acquire_timeout(Duration::from_secs(3))
        .connect_with(options(url)?.options([
            ("statement_timeout", "5s"),
            ("lock_timeout", "3s"),
            ("idle_in_transaction_session_timeout", "10s"),
        ]))
        .await
        .context("Cannot connect to PostgreSQL with DATABASE_DELIVERY_URL")?;
    check_role(&pool).await?;
    let reads_accounts: bool =
        sqlx::query_scalar("select has_table_privilege(current_user, 'users', 'select')")
            .fetch_one(&pool)
            .await
            .context("Cannot check the delivery role")?;
    ensure!(
        !reads_accounts,
        "DATABASE_DELIVERY_URL must use the rushwork_delivery role. This role can read accounts"
    );
    Ok(pool)
}

async fn check_postgres(pool: &PgPool) -> anyhow::Result<()> {
    let version = sqlx::query_scalar("select current_setting('server_version_num')::int")
        .fetch_one(pool)
        .await
        .context("Cannot read the version of PostgreSQL")?;
    new_enough(version)
}

/// PostgreSQL writes 18.7 as 180007.
fn new_enough(version: i32) -> anyhow::Result<()> {
    ensure!(
        version >= OLDEST_POSTGRES,
        "PostgreSQL {}.{} has known security holes. Install 18.7 or newer",
        version / 10_000,
        version % 10_000
    );
    Ok(())
}

/// PostgreSQL lets superusers and table owners skip row security, so the server refuses to run as one.
async fn check_role(pool: &PgPool) -> anyhow::Result<()> {
    let too_strong: bool = sqlx::query_scalar(
        "select rolsuper or rolbypassrls or rolcreaterole or has_schema_privilege(current_user, 'public', 'create')
         from pg_roles where rolname = current_user",
    )
    .fetch_one(pool)
    .await
    .context("Cannot check the database role")?;
    ensure!(
        !too_strong,
        "The server must connect with the rushwork_app and rushwork_delivery roles. This role can change tables or skip row security"
    );
    Ok(())
}

async fn check_version(pool: &PgPool) -> anyhow::Result<()> {
    let applied: Vec<i64> =
        sqlx::query_scalar("select version from _sqlx_migrations where success")
            .fetch_all(pool)
            .await
            .ok()
            .context("The database is not set up. Run: rushwork migrate")?;
    let applied: HashSet<i64> = applied.into_iter().collect();
    ensure!(
        MIGRATIONS
            .iter()
            .all(|migration| applied.contains(&migration.version)),
        "The database is older than this version of Rushwork. Run: rushwork migrate"
    );
    Ok(())
}

pub async fn migrate(url: &SecretString) -> anyhow::Result<()> {
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(Duration::from_secs(10))
        .connect_with(options(url)?)
        .await
        .context("Cannot connect to PostgreSQL")?;
    check_postgres(&pool).await?;
    MIGRATIONS
        .run(&pool)
        .await
        .context("A migration failed. Nothing from it was kept")?;
    pool.close().await;
    Ok(())
}

/// Connects on first use, so the server also starts while Redis is down.
pub fn connect_redis(url: &SecretString) -> anyhow::Result<ConnectionManager> {
    let client = redis::Client::open(url.expose_secret())
        .ok()
        .context("REDIS_URL is not valid")?;
    let config = ConnectionManagerConfig::new()
        .set_number_of_retries(1)
        .set_connection_timeout(Some(Duration::from_secs(1)))
        .set_response_timeout(Some(Duration::from_secs(1)));
    ConnectionManager::new_lazy_with_config(client, config)
        .ok()
        .context("Cannot prepare the Redis connection")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_with_known_holes_is_refused() {
        for old in [170_011, 180_000, 180_006] {
            assert!(new_enough(old).is_err(), "{old}");
        }
        assert!(
            new_enough(180_006)
                .unwrap_err()
                .to_string()
                .contains("18.6")
        );
        for good in [180_007, 180_010, 190_000] {
            new_enough(good).unwrap();
        }
    }
}
