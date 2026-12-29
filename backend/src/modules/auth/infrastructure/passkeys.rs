use serde::{Serialize, de::DeserializeOwned};
use sqlx::{PgConnection, PgPool, types::Json};
use webauthn_rs::prelude::Passkey;

use crate::{
    error::Error,
    modules::auth::{
        domain::{
            ids::{PasskeyId, SessionId, UserId},
            token::Token,
        },
        dto::PasskeyShown,
    },
};

pub const MOST: i64 = 10;

/// What an answer of a device may be used for. An answer for one never counts for another.
#[derive(Clone, Copy, Debug, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Purpose {
    SignIn,
    Check,
    Add,
}

pub async fn ask(
    database: &PgPool,
    purpose: Purpose,
    session: Option<SessionId>,
    state: impl Serialize,
) -> Result<Token, Error> {
    let token = Token::random()?;
    let state = serde_json::to_value(state).map_err(|_| Error::Internal)?;
    sqlx::query("insert into passkey_tries (token_hash, purpose, session_id, state) values ($1, $2, $3, $4)")
        .bind(token.hash().as_slice())
        .bind(purpose)
        .bind(session)
        .bind(state)
        .execute(database)
        .await?;
    Ok(token)
}

/// The question behind an answer. Gone after this, so a second answer finds nothing.
pub async fn take<T: DeserializeOwned>(
    database: &PgPool,
    token: Option<Token>,
    purpose: Purpose,
    session: Option<SessionId>,
) -> Result<T, Error> {
    let token = token.ok_or(Error::AttemptOver)?;
    let state: Option<serde_json::Value> = sqlx::query_scalar(
        "delete from passkey_tries
         where token_hash = $1 and purpose = $2 and session_id is not distinct from $3 and ends_at > now()
         returning state",
    )
    .bind(token.hash().as_slice())
    .bind(purpose)
    .bind(session)
    .fetch_optional(database)
    .await?;
    serde_json::from_value(state.ok_or(Error::AttemptOver)?).map_err(|_| Error::Internal)
}

pub async fn list(database: &PgPool, user: UserId) -> Result<Vec<PasskeyShown>, Error> {
    let list = sqlx::query_as(
        "select id, name, created_at as added_at, last_used_at from passkeys where user_id = $1 order by created_at, id",
    );
    Ok(list.bind(user).fetch_all(database).await?)
}

pub async fn keys_of(database: &PgPool, user: UserId) -> Result<Vec<Passkey>, Error> {
    let keys: Vec<Json<Passkey>> =
        sqlx::query_scalar("select passkey from passkeys where user_id = $1")
            .bind(user)
            .fetch_all(database)
            .await?;
    Ok(keys.into_iter().map(|Json(key)| key).collect())
}

#[derive(sqlx::FromRow)]
pub struct Found {
    pub id: PasskeyId,
    pub user_id: UserId,
    pub security_version: i32,
    pub active: bool,
    pub passkey: Json<Passkey>,
}

pub async fn find(
    database: &PgPool,
    user: UserId,
    credential: &[u8],
) -> Result<Option<Found>, Error> {
    let found = sqlx::query_as(
        "select p.id, p.user_id, u.security_version, u.status = 'active' as active, p.passkey
         from passkeys p join users u on u.id = p.user_id where p.credential_id = $1 and p.user_id = $2",
    );
    Ok(found
        .bind(credential)
        .bind(user)
        .fetch_optional(database)
        .await?)
}

pub async fn used(db: &mut PgConnection, id: PasskeyId, passkey: &Passkey) -> Result<bool, Error> {
    let used = sqlx::query("update passkeys set passkey = $2, last_used_at = now() where id = $1")
        .bind(id)
        .bind(Json(passkey))
        .execute(db)
        .await?;
    Ok(used.rows_affected() == 1)
}

/// Returns false when there are 10 already, or when this one is known.
pub async fn add(
    db: &mut PgConnection,
    user: UserId,
    name: &str,
    passkey: &Passkey,
) -> Result<bool, Error> {
    // Two at the same moment would both count 9.
    sqlx::query("select 1 from users where id = $1 for update")
        .bind(user)
        .execute(&mut *db)
        .await?;
    let added = sqlx::query(
        "insert into passkeys (id, user_id, credential_id, name, passkey)
         select $1, $2, $3, $4, $5 where (select count(*) from passkeys where user_id = $2) < $6
         on conflict do nothing",
    )
    .bind(PasskeyId::new())
    .bind(user)
    .bind(passkey.cred_id().as_slice())
    .bind(name)
    .bind(Json(passkey))
    .bind(MOST)
    .execute(db)
    .await?;
    Ok(added.rows_affected() == 1)
}

pub async fn remove(db: &mut PgConnection, user: UserId, id: PasskeyId) -> Result<bool, Error> {
    let removed = sqlx::query("delete from passkeys where id = $1 and user_id = $2")
        .bind(id)
        .bind(user)
        .execute(db)
        .await?;
    Ok(removed.rows_affected() == 1)
}
