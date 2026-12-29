//! One-time links that arrive by email. Only the hash of the token is stored.

use sqlx::{PgConnection, PgPool};

use super::hasher::StoredHash;
use crate::{
    error::Error,
    modules::auth::domain::{
        fields::Email,
        ids::{LinkId, UserId},
        token::Token,
    },
};

#[derive(Clone, Copy, Debug, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Purpose {
    ConfirmEmail,
    Reset,
    ChangeEmail,
    StopChange,
}

#[derive(sqlx::FromRow)]
pub struct Holder {
    pub user_id: UserId,
    pub name: String,
    pub email: String,
    #[sqlx(flatten)]
    pub hash: StoredHash,
}

/// Looks without using the link up, so a refused password does not cost the person their link.
pub async fn find(
    database: &PgPool,
    purpose: Purpose,
    token: &Token,
) -> Result<Option<Holder>, Error> {
    let holder = sqlx::query_as(
        "select t.user_id, u.name, u.email, c.encrypted_hash, c.key_id
         from email_action_tokens t join users u on u.id = t.user_id join password_credentials c on c.user_id = u.id
         where t.token_hash = $1 and t.purpose = $2 and t.used_at is null and t.expires_at > now() and u.status = 'active'",
    );
    Ok(holder
        .bind(token.hash().as_slice())
        .bind(purpose)
        .fetch_optional(database)
        .await?)
}

#[derive(sqlx::FromRow)]
pub struct Used {
    pub user_id: UserId,
    new_email: Option<String>,
}

impl Used {
    pub fn new_email(&self) -> Option<Email> {
        self.new_email
            .as_deref()
            .and_then(|text| Email::parse(text).ok())
    }
}

/// Of two requests at the same moment, one gets the row and the other gets nothing.
pub async fn use_up(
    db: &mut PgConnection,
    purpose: Purpose,
    token: &Token,
) -> Result<Option<Used>, Error> {
    let used = sqlx::query_as(
        "update email_action_tokens set used_at = now()
         where token_hash = $1 and purpose = $2 and used_at is null and expires_at > now()
         returning user_id, new_email",
    );
    Ok(used
        .bind(token.hash().as_slice())
        .bind(purpose)
        .fetch_optional(db)
        .await?)
}

pub async fn cancel(
    db: &mut PgConnection,
    user: UserId,
    purposes: &[Purpose],
) -> Result<u64, Error> {
    let mut cancelled = 0;
    for purpose in purposes {
        let done = sqlx::query("update email_action_tokens set used_at = now() where user_id = $1 and purpose = $2 and used_at is null")
            .bind(user)
            .bind(purpose)
            .execute(&mut *db)
            .await?;
        cancelled += done.rows_affected();
    }
    Ok(cancelled)
}

/// The link itself is made later, by the worker.
pub async fn prepare(
    db: &mut PgConnection,
    user: UserId,
    purpose: Purpose,
    new_email: Option<&Email>,
) -> Result<LinkId, Error> {
    let id = LinkId::new();
    sqlx::query(
        "insert into email_action_tokens (id, user_id, purpose, new_email, new_email_normalized) values ($1, $2, $3, $4, $5)",
    )
    .bind(id)
    .bind(user)
    .bind(purpose)
    .bind(new_email.map(|email| &email.shown))
    .bind(new_email.map(|email| &email.normalized))
    .execute(db)
    .await?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
pub struct Prepared {
    pub user_id: UserId,
    pub email: String,
    pub new_email: Option<String>,
    /// Somebody else already uses the new address.
    pub taken_by: Option<UserId>,
}

/// Gives a prepared link its token. `None` when it was cancelled, used or is too old.
pub async fn activate(
    database: &PgPool,
    link: LinkId,
    token: &Token,
) -> Result<Option<Prepared>, Error> {
    let prepared = sqlx::query_as(
        "update email_action_tokens t set token_hash = $2 from users u
         where t.id = $1 and u.id = t.user_id and t.used_at is null and t.expires_at > now()
         returning t.user_id, u.email, t.new_email,
                   (select o.id from users o where o.email_normalized = t.new_email_normalized) as taken_by",
    );
    Ok(prepared
        .bind(link)
        .bind(token.hash().as_slice())
        .fetch_optional(database)
        .await?)
}

/// A reset link lives for 30 minutes from the moment it is sent. Older ones stop working.
pub async fn create_reset(database: &PgPool, user: UserId, token: &Token) -> Result<(), Error> {
    let mut db = database.begin().await?;
    cancel(&mut db, user, &[Purpose::Reset]).await?;
    sqlx::query(
        "insert into email_action_tokens (id, user_id, purpose, token_hash, expires_at)
         values ($1, $2, 'reset', $3, now() + interval '30 minutes')",
    )
    .bind(LinkId::new())
    .bind(user)
    .bind(token.hash().as_slice())
    .execute(&mut *db)
    .await?;
    db.commit().await?;
    Ok(())
}
