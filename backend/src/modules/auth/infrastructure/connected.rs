use sqlx::{PgConnection, PgPool};

use super::providers::Identity;
use crate::{
    error::Error,
    modules::auth::{
        domain::{
            ids::{ConnectedId, SessionId, UserId},
            provider::Provider,
            token::Token,
        },
        dto::Connected,
    },
};

pub async fn leave(
    database: &PgPool,
    provider: Provider,
    session: Option<SessionId>,
    next: &str,
) -> Result<Token, Error> {
    let token = Token::random()?;
    sqlx::query(
        "insert into provider_tries (token_hash, provider, session_id, next) values ($1, $2, $3, $4)",
    )
    .bind(token.hash().as_slice())
    .bind(provider)
    .bind(session)
    .bind(next)
    .execute(database)
    .await?;
    Ok(token)
}

#[derive(sqlx::FromRow)]
pub struct Left {
    pub session_id: Option<SessionId>,
    pub next: String,
}

/// Gone after this, so one trip comes back once.
pub async fn come_back(
    database: &PgPool,
    provider: Provider,
    token: &Token,
) -> Result<Option<Left>, Error> {
    let left = sqlx::query_as(
        "delete from provider_tries where token_hash = $1 and provider = $2 and ends_at > now() returning session_id, next",
    );
    Ok(left
        .bind(token.hash().as_slice())
        .bind(provider)
        .fetch_optional(database)
        .await?)
}

pub async fn list(database: &PgPool, user: UserId) -> Result<Vec<Connected>, Error> {
    let list = sqlx::query_as(
        "select id, provider, label, created_at as added_at, last_used_at from connected_accounts
         where user_id = $1 order by provider",
    );
    Ok(list.bind(user).fetch_all(database).await?)
}

#[derive(sqlx::FromRow)]
pub struct Found {
    pub id: ConnectedId,
    pub user_id: UserId,
    pub security_version: i32,
    pub active: bool,
}

/// By the ID at the provider only. The email address there is never compared with ours.
pub async fn find(database: &PgPool, who: &Identity) -> Result<Option<Found>, Error> {
    let found = sqlx::query_as(
        "select c.id, c.user_id, u.security_version, u.status = 'active' as active
         from connected_accounts c join users u on u.id = c.user_id where c.issuer = $1 and c.subject = $2",
    );
    Ok(found
        .bind(&who.issuer)
        .bind(&who.subject)
        .fetch_optional(database)
        .await?)
}

pub async fn used(db: &mut PgConnection, id: ConnectedId) -> Result<bool, Error> {
    let used = sqlx::query("update connected_accounts set last_used_at = now() where id = $1")
        .bind(id)
        .execute(db)
        .await?;
    Ok(used.rows_affected() == 1)
}

/// Returns false when it is connected already, here or to somebody else, or when this person has one of that provider.
pub async fn add(
    db: &mut PgConnection,
    user: UserId,
    provider: Provider,
    who: &Identity,
) -> Result<bool, Error> {
    let label: String = who.label.chars().take(320).collect();
    let added = sqlx::query(
        "insert into connected_accounts (id, user_id, provider, issuer, subject, label) values ($1, $2, $3, $4, $5, $6)
         on conflict do nothing",
    )
    .bind(ConnectedId::new())
    .bind(user)
    .bind(provider)
    .bind(&who.issuer)
    .bind(&who.subject)
    .bind(label)
    .execute(db)
    .await?;
    Ok(added.rows_affected() == 1)
}

pub async fn remove(
    db: &mut PgConnection,
    user: UserId,
    id: ConnectedId,
) -> Result<Option<Provider>, Error> {
    let removed = sqlx::query_scalar(
        "delete from connected_accounts where id = $1 and user_id = $2 returning provider",
    );
    Ok(removed.bind(id).bind(user).fetch_optional(db).await?)
}
