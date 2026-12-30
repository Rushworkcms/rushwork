use sqlx::{PgConnection, PgExecutor, PgPool};
use uuid::Uuid;

use super::hasher::StoredHash;
use crate::{
    error::Error,
    modules::auth::{
        domain::{fields::Email, ids::UserId},
        dto::{Account, Person},
    },
};

pub struct NewUser<'a> {
    pub id: UserId,
    pub name: &'a str,
    pub email: &'a Email,
    pub hash: &'a StoredHash,
    pub installation_owner: bool,
    pub email_confirmed: bool,
}

/// Returns false when the address already has an account.
pub async fn create(db: &mut PgConnection, user: NewUser<'_>) -> Result<bool, Error> {
    let created = sqlx::query(
        "insert into users (id, email, email_normalized, name, installation_owner, email_confirmed_at)
         values ($1, $2, $3, $4, $5, case when $6 then now() end)
         on conflict (email_normalized) do nothing",
    )
    .bind(user.id)
    .bind(&user.email.shown)
    .bind(&user.email.normalized)
    .bind(user.name)
    .bind(user.installation_owner)
    .bind(user.email_confirmed)
    .execute(&mut *db)
    .await?;
    if created.rows_affected() == 0 {
        return Ok(false);
    }
    sqlx::query(
        "insert into password_credentials (user_id, encrypted_hash, key_id) values ($1, $2, $3)",
    )
    .bind(user.id)
    .bind(&user.hash.encrypted_hash)
    .bind(&user.hash.key_id)
    .execute(db)
    .await?;
    Ok(true)
}

pub async fn read(database: &PgPool, user: UserId) -> Result<Account, Error> {
    let account = sqlx::query_as(
        "select u.name, u.email, u.email_confirmed_at is not null as email_confirmed, c.changed_at as password_changed_at,
                (select t.new_email from email_action_tokens t
                 where t.user_id = u.id and t.purpose = 'change_email' and t.used_at is null and t.expires_at > now()
                 order by t.created_at desc limit 1) as new_email
         from users u join password_credentials c on c.user_id = u.id where u.id = $1",
    );
    Ok(account.bind(user).fetch_one(database).await?)
}

/// `everyone` is the setting that asks all people for two-step codes.
pub async fn person(db: &mut PgConnection, user: UserId, everyone: bool) -> Result<Person, Error> {
    let person = sqlx::query_as(
        "select id, name, email, email_confirmed_at is not null as email_confirmed, installation_owner,
                ($2 or two_step_required(id)) and not two_step_on(id) as two_step_missing
         from users where id = $1",
    );
    Ok(person.bind(user).bind(everyone).fetch_one(db).await?)
}

pub async fn rename(db: &mut PgConnection, user: UserId, name: &str) -> Result<(), Error> {
    sqlx::query("update users set name = $2 where id = $1")
        .bind(user)
        .bind(name)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn password(database: &PgPool, user: UserId) -> Result<StoredHash, Error> {
    let hash = sqlx::query_as(
        "select encrypted_hash, key_id from password_credentials where user_id = $1",
    );
    Ok(hash.bind(user).fetch_one(database).await?)
}

/// Every session made before this moment is dead, because it holds the old number.
pub async fn replace_password(
    db: &mut PgConnection,
    user: UserId,
    hash: &StoredHash,
) -> Result<i32, Error> {
    sqlx::query("update password_credentials set encrypted_hash = $2, key_id = $3, changed_at = now() where user_id = $1")
        .bind(user)
        .bind(&hash.encrypted_hash)
        .bind(&hash.key_id)
        .execute(&mut *db)
        .await?;
    raise_security_version(db, user).await
}

pub async fn raise_security_version(db: &mut PgConnection, user: UserId) -> Result<i32, Error> {
    let version = sqlx::query_scalar(
        "update users set security_version = security_version + 1 where id = $1 returning security_version",
    );
    Ok(version.bind(user).fetch_one(db).await?)
}

/// The same password with a newer key or stronger settings. Does nothing if the password changed meanwhile.
pub async fn refresh_hash(
    database: &PgPool,
    user: UserId,
    old: &StoredHash,
    new: &StoredHash,
) -> Result<(), Error> {
    sqlx::query("update password_credentials set encrypted_hash = $3, key_id = $4 where user_id = $1 and encrypted_hash = $2")
        .bind(user)
        .bind(&old.encrypted_hash)
        .bind(&new.encrypted_hash)
        .bind(&new.key_id)
        .execute(database)
        .await?;
    Ok(())
}

pub async fn confirm_email(db: &mut PgConnection, user: UserId) -> Result<(), Error> {
    sqlx::query(
        "update users set email_confirmed_at = coalesce(email_confirmed_at, now()) where id = $1",
    )
    .bind(user)
    .execute(db)
    .await?;
    Ok(())
}

/// Returns false when somebody took the address in the meantime.
pub async fn change_email(
    db: &mut PgConnection,
    user: UserId,
    email: &Email,
) -> Result<bool, Error> {
    let changed = sqlx::query("update users set email = $2, email_normalized = $3, email_confirmed_at = now() where id = $1")
        .bind(user)
        .bind(&email.shown)
        .bind(&email.normalized)
        .execute(db)
        .await;
    match changed {
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => Ok(false),
        other => Ok(other?.rows_affected() == 1),
    }
}

/// An account that can take an email link. An unconfirmed address may belong to somebody else.
pub async fn find_reachable(database: &PgPool, email: &Email) -> Result<Option<UserId>, Error> {
    let user = sqlx::query_scalar(
        "select id from users where email_normalized = $1 and email_confirmed_at is not null and status = 'active'",
    );
    Ok(user
        .bind(&email.normalized)
        .fetch_optional(database)
        .await?)
}

pub async fn find_unconfirmed(database: &PgPool, email: &Email) -> Result<Option<UserId>, Error> {
    let user = sqlx::query_scalar(
        "select id from users where email_normalized = $1 and email_confirmed_at is null",
    );
    Ok(user
        .bind(&email.normalized)
        .fetch_optional(database)
        .await?)
}

pub async fn find(database: impl PgExecutor<'_>, email: &Email) -> Result<Option<UserId>, Error> {
    let user = sqlx::query_scalar("select id from users where email_normalized = $1");
    Ok(user
        .bind(&email.normalized)
        .fetch_optional(database)
        .await?)
}

#[derive(sqlx::FromRow)]
pub struct Registration {
    pub id: Uuid,
    pub email: String,
    pub name: String,
    #[sqlx(flatten)]
    pub hash: StoredHash,
}

pub async fn save_registration(
    db: &mut PgConnection,
    id: Uuid,
    name: &str,
    email: &Email,
    hash: &StoredHash,
) -> Result<(), Error> {
    sqlx::query(
        "insert into registrations (id, email, email_normalized, name, encrypted_hash, key_id) values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(&email.shown)
    .bind(&email.normalized)
    .bind(name)
    .bind(&hash.encrypted_hash)
    .bind(&hash.key_id)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn newest_registration(database: &PgPool, email: &Email) -> Result<Option<Uuid>, Error> {
    let id = sqlx::query_scalar(
        "select id from registrations where email_normalized = $1 and expires_at > now() order by created_at desc limit 1",
    );
    Ok(id.bind(&email.normalized).fetch_optional(database).await?)
}

pub async fn find_registration(
    database: &PgPool,
    token_hash: [u8; 32],
) -> Result<Option<Registration>, Error> {
    let registration = sqlx::query_as(
        "select id, email, name, encrypted_hash, key_id from registrations where token_hash = $1 and expires_at > now()",
    );
    Ok(registration
        .bind(token_hash.as_slice())
        .fetch_optional(database)
        .await?)
}

/// Uses up the link. Returns false when another request was faster.
pub async fn use_registration(db: &mut PgConnection, token_hash: [u8; 32]) -> Result<bool, Error> {
    let used =
        sqlx::query("delete from registrations where token_hash = $1 and expires_at > now()")
            .bind(token_hash.as_slice())
            .execute(db)
            .await?;
    Ok(used.rows_affected() == 1)
}

pub async fn forget_registrations(db: &mut PgConnection, email: &Email) -> Result<(), Error> {
    sqlx::query("delete from registrations where email_normalized = $1")
        .bind(&email.normalized)
        .execute(db)
        .await?;
    Ok(())
}

/// Called by the worker right before it sends. An older link for this registration stops working.
pub async fn set_registration_token(
    database: &PgPool,
    id: Uuid,
    token_hash: [u8; 32],
) -> Result<Option<String>, Error> {
    let email = sqlx::query_scalar(
        "update registrations set token_hash = $2 where id = $1 and expires_at > now() returning email",
    );
    Ok(email
        .bind(id)
        .bind(token_hash.as_slice())
        .fetch_optional(database)
        .await?)
}

#[derive(sqlx::FromRow)]
pub struct Reader {
    pub email: String,
    pub confirmed: bool,
}

/// Who a message goes to.
pub async fn reader(database: &PgPool, user: UserId) -> Result<Option<Reader>, Error> {
    let reader = sqlx::query_as(
        "select email, email_confirmed_at is not null as confirmed from users where id = $1",
    );
    Ok(reader.bind(user).fetch_optional(database).await?)
}

pub async fn runs_the_server(database: &PgPool, user: UserId) -> Result<bool, Error> {
    let owner = sqlx::query_scalar("select installation_owner from users where id = $1");
    Ok(owner.bind(user).fetch_one(database).await?)
}

pub async fn is_open(database: impl PgExecutor<'_>, user: UserId) -> Result<bool, Error> {
    let open = sqlx::query_scalar(
        "select exists (select 1 from users where id = $1 and status = 'active')",
    );
    Ok(open.bind(user).fetch_one(database).await?)
}

/// Returns false when the account already was that way.
pub async fn set_open(db: &mut PgConnection, user: UserId, open: bool) -> Result<bool, Error> {
    let changed = sqlx::query("update users set status = $2 where id = $1 and status <> $2")
        .bind(user)
        .bind(if open { "active" } else { "suspended" })
        .execute(db)
        .await?;
    Ok(changed.rows_affected() == 1)
}
