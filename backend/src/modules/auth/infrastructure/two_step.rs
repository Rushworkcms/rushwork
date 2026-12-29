//! Authenticator apps, recovery codes, and sign-ins that still wait for a code.

use sqlx::{PgConnection, PgPool};
use uuid::Uuid;

use crate::{
    error::Error,
    modules::auth::{
        domain::{
            ids::{DeviceId, UserId},
            token::Token,
        },
        dto::TwoStep,
    },
};

/// Wrong codes, for one sign-in and for adding one app.
pub const TRIES: i32 = 5;

#[derive(sqlx::FromRow)]
pub struct Stored {
    pub id: Uuid,
    pub encrypted_secret: Vec<u8>,
    pub key_id: String,
}

/// Starts to add an app. One that was started before and never finished is replaced.
pub async fn prepare(
    db: &mut PgConnection,
    user: UserId,
    encrypted_secret: &[u8],
    key_id: &str,
) -> Result<(), Error> {
    sqlx::query(
        "insert into mfa_authenticators (id, user_id, encrypted_secret, key_id) values ($1, $2, $3, $4)
         on conflict (user_id, state) do update set id = excluded.id, encrypted_secret = excluded.encrypted_secret,
            key_id = excluded.key_id, failures = 0, created_at = now()",
    )
    .bind(Uuid::now_v7())
    .bind(user)
    .bind(encrypted_secret)
    .bind(key_id)
    .execute(db)
    .await?;
    Ok(())
}

/// Counts a try before the code is checked. `None` when there are no tries left, or half an hour is over.
pub async fn try_waiting(database: &PgPool, user: UserId) -> Result<Option<Stored>, Error> {
    let waiting = sqlx::query_as(
        "update mfa_authenticators set failures = failures + 1
         where user_id = $1 and state = 'waiting' and failures < $2 and created_at > now() - interval '30 minutes'
         returning id, encrypted_secret, key_id",
    );
    Ok(waiting
        .bind(user)
        .bind(TRIES)
        .fetch_optional(database)
        .await?)
}

/// The old app stops in the same moment. Returns false when another request was faster.
pub async fn activate(
    db: &mut PgConnection,
    user: UserId,
    app: Uuid,
    step: i64,
) -> Result<bool, Error> {
    sqlx::query("delete from mfa_authenticators where user_id = $1 and state = 'active'")
        .bind(user)
        .execute(&mut *db)
        .await?;
    let activated = sqlx::query(
        "update mfa_authenticators set state = 'active', confirmed_at = now(), last_step = $2
         where id = $1 and state = 'waiting'",
    )
    .bind(app)
    .bind(step)
    .execute(db)
    .await?;
    Ok(activated.rows_affected() == 1)
}

pub async fn active(db: &mut PgConnection, user: UserId) -> Result<Option<Stored>, Error> {
    let active = sqlx::query_as(
        "select id, encrypted_secret, key_id from mfa_authenticators where user_id = $1 and state = 'active'",
    );
    Ok(active.bind(user).fetch_optional(db).await?)
}

/// Of two requests with the same code, one gets true. An older code never works after a newer one.
pub async fn use_step(db: &mut PgConnection, app: Uuid, step: i64) -> Result<bool, Error> {
    let used = sqlx::query(
        "update mfa_authenticators set last_step = $2 where id = $1 and last_step < $2",
    )
    .bind(app)
    .bind(step)
    .execute(db)
    .await?;
    Ok(used.rows_affected() == 1)
}

pub async fn use_recovery_code(
    db: &mut PgConnection,
    user: UserId,
    hash: [u8; 32],
) -> Result<bool, Error> {
    let used = sqlx::query(
        "update mfa_recovery_codes set used_at = now() where code_hash = $1 and user_id = $2 and used_at is null",
    )
    .bind(hash.as_slice())
    .bind(user)
    .execute(db)
    .await?;
    Ok(used.rows_affected() == 1)
}

/// Every older code stops working.
pub async fn replace_recovery_codes(
    db: &mut PgConnection,
    user: UserId,
    hashes: Vec<Vec<u8>>,
) -> Result<(), Error> {
    sqlx::query("delete from mfa_recovery_codes where user_id = $1")
        .bind(user)
        .execute(&mut *db)
        .await?;
    sqlx::query(
        "insert into mfa_recovery_codes (user_id, code_hash) select $1, hash from unnest($2) as hash",
    )
    .bind(user)
    .bind(hashes)
    .execute(db)
    .await?;
    Ok(())
}

/// Removes the app, one that is being added, and all recovery codes. Returns false when it was off already.
pub async fn turn_off(db: &mut PgConnection, user: UserId) -> Result<bool, Error> {
    sqlx::query("delete from mfa_recovery_codes where user_id = $1")
        .bind(user)
        .execute(&mut *db)
        .await?;
    sqlx::query("delete from mfa_authenticators where user_id = $1 and state = 'waiting'")
        .bind(user)
        .execute(&mut *db)
        .await?;
    let removed = sqlx::query("delete from mfa_authenticators where user_id = $1")
        .bind(user)
        .execute(db)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn is_on(database: &PgPool, user: UserId) -> Result<bool, Error> {
    let on = sqlx::query_scalar("select two_step_on($1)");
    Ok(on.bind(user).fetch_one(database).await?)
}

pub async fn is_required(database: &PgPool, user: UserId) -> Result<bool, Error> {
    let required = sqlx::query_scalar("select two_step_required($1)");
    Ok(required.bind(user).fetch_one(database).await?)
}

pub async fn describe(database: &PgPool, user: UserId) -> Result<TwoStep, Error> {
    let state = sqlx::query_as(
        "select two_step_required(u.id) as required, a.confirmed_at as added_at,
                (select count(*) from mfa_recovery_codes c where c.user_id = u.id and c.used_at is null) as recovery_codes_left
         from users u left join mfa_authenticators a on a.user_id = u.id and a.state = 'active' where u.id = $1",
    );
    Ok(state.bind(user).fetch_one(database).await?)
}

pub async fn challenge(
    db: &mut PgConnection,
    user: UserId,
    security_version: i32,
    device: Option<DeviceId>,
) -> Result<Token, Error> {
    let token = Token::random()?;
    sqlx::query(
        "insert into sign_in_challenges (id, user_id, token_hash, security_version, device_id) values ($1, $2, $3, $4, $5)",
    )
    .bind(Uuid::now_v7())
    .bind(user)
    .bind(token.hash().as_slice())
    .bind(security_version)
    .bind(device)
    .execute(db)
    .await?;
    Ok(token)
}

#[derive(sqlx::FromRow)]
pub struct Challenge {
    pub id: Uuid,
    pub user_id: UserId,
    pub security_version: i32,
    pub device_id: Option<DeviceId>,
    /// With this try.
    pub failures: i32,
    pub email: String,
}

/// Counts a try before the code is checked, so many guesses at once cannot escape it.
/// `None` when the tries or the 5 minutes are over, or the password changed meanwhile.
pub async fn try_challenge(database: &PgPool, token: &Token) -> Result<Option<Challenge>, Error> {
    let challenge = sqlx::query_as(
        "update sign_in_challenges c set failures = c.failures + 1 from users u
         where c.token_hash = $1 and c.failures < $2 and c.ends_at > now()
           and u.id = c.user_id and u.status = 'active' and u.security_version = c.security_version
         returning c.id, c.user_id, c.security_version, c.device_id, c.failures, u.email",
    );
    Ok(challenge
        .bind(token.hash().as_slice())
        .bind(TRIES)
        .fetch_optional(database)
        .await?)
}

/// One challenge gives one session. Returns false when another request was faster.
pub async fn finish_challenge(db: &mut PgConnection, challenge: Uuid) -> Result<bool, Error> {
    let finished = sqlx::query("delete from sign_in_challenges where id = $1")
        .bind(challenge)
        .execute(db)
        .await?;
    Ok(finished.rows_affected() == 1)
}
