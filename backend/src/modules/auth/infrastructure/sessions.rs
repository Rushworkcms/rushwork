use sqlx::{PgConnection, PgPool};

use crate::{
    error::Error,
    middleware::client::Client,
    modules::auth::{
        domain::{
            ids::{DeviceId, SessionId, UserId},
            token::Token,
        },
        dto::Device,
    },
};

#[derive(sqlx::FromRow)]
pub struct Live {
    pub id: SessionId,
    pub user_id: UserId,
    pub security_version: i32,
    /// Two-step codes are on.
    pub two_step: bool,
    /// They are required here and still off, so this session may only set them up or sign out.
    pub limited: bool,
    /// The password, and the code where there is one, were checked in the last 10 minutes.
    pub fresh: bool,
    /// The last activity is written at most once a minute.
    pub touch: bool,
}

macro_rules! live {
    ($by:literal) => {
        concat!(
            "select s.id, s.user_id, s.security_version, two_step_on(u.id) as two_step,
                    ($2 or two_step_required(u.id)) and not two_step_on(u.id) as limited,
                    s.checked_at > now() - interval '10 minutes' as fresh,
                    s.last_seen_at < now() - interval '1 minute' as touch
             from sessions s join users u on u.id = s.user_id
             where ",
            $by,
            " = $1 and s.ended_at is null and s.idle_ends_at > now() and s.ends_at > now()
               and s.security_version = u.security_version and u.status = 'active'"
        )
    };
}

/// Asked on every request, so an ended session is dead at once.
/// `everyone` is the setting that asks all people for two-step codes.
pub async fn find(database: &PgPool, token: &Token, everyone: bool) -> Result<Option<Live>, Error> {
    let live = sqlx::query_as(live!("s.token_hash"));
    Ok(live
        .bind(token.hash().as_slice())
        .bind(everyone)
        .fetch_optional(database)
        .await?)
}

/// For something that a session handed out. The ID alone proves nothing, so the caller has checked a signature.
pub async fn still(
    database: &PgPool,
    session: SessionId,
    everyone: bool,
) -> Result<Option<Live>, Error> {
    let live = sqlx::query_as(live!("s.id"));
    Ok(live
        .bind(session)
        .bind(everyone)
        .fetch_optional(database)
        .await?)
}

pub async fn touch(database: &PgPool, session: SessionId, idle_minutes: i32) -> Result<(), Error> {
    sqlx::query(
        "update sessions set last_seen_at = now(), idle_ends_at = least(now() + make_interval(mins => $2), ends_at) where id = $1",
    )
    .bind(session)
    .bind(idle_minutes)
    .execute(database)
    .await?;
    Ok(())
}

pub struct NewSession<'a> {
    pub user: UserId,
    pub security_version: i32,
    pub device: DeviceId,
    pub client: &'a Client,
    pub idle_minutes: i32,
    pub total_hours: i32,
}

/// Always a new value. One that was planted in the browser before is worthless.
pub async fn create(
    db: &mut PgConnection,
    new: NewSession<'_>,
) -> Result<(SessionId, Token), Error> {
    let (id, token) = (SessionId::new(), Token::random()?);
    sqlx::query(
        "insert into sessions (id, user_id, token_hash, security_version, device_id, device_label, address, idle_ends_at, ends_at)
         values ($1, $2, $3, $4, $5, $6, $7,
                 now() + least(make_interval(mins => $8), make_interval(hours => $9)), now() + make_interval(hours => $9))",
    )
    .bind(id)
    .bind(new.user)
    .bind(token.hash().as_slice())
    .bind(new.security_version)
    .bind(new.device)
    .bind(&new.client.device)
    .bind(new.client.address)
    .bind(new.idle_minutes)
    .bind(new.total_hours)
    .execute(db)
    .await?;
    Ok((id, token))
}

/// Keeps this session after a sensitive change or a new check, with a new value. The old one stops at once.
pub async fn renew(
    db: &mut PgConnection,
    session: SessionId,
    security_version: i32,
) -> Result<Token, Error> {
    let token = Token::random()?;
    let renewed = sqlx::query("update sessions set token_hash = $2, security_version = $3 where id = $1 and ended_at is null")
        .bind(session)
        .bind(token.hash().as_slice())
        .bind(security_version)
        .execute(db)
        .await?;
    if renewed.rows_affected() == 1 {
        Ok(token)
    } else {
        Err(Error::NotSignedIn)
    }
}

/// Call it right after the password, and the code where there is one, were checked.
pub async fn mark_checked(db: &mut PgConnection, session: SessionId) -> Result<(), Error> {
    sqlx::query("update sessions set checked_at = now() where id = $1")
        .bind(session)
        .execute(db)
        .await?;
    Ok(())
}

pub async fn end(db: &mut PgConnection, token: &Token) -> Result<Option<UserId>, Error> {
    let user = sqlx::query_scalar(
        "update sessions set ended_at = now() where token_hash = $1 and ended_at is null returning user_id",
    );
    Ok(user
        .bind(token.hash().as_slice())
        .fetch_optional(db)
        .await?)
}

pub async fn end_all(
    db: &mut PgConnection,
    user: UserId,
    except: Option<SessionId>,
) -> Result<(), Error> {
    sqlx::query("update sessions set ended_at = now() where user_id = $1 and ended_at is null and id is distinct from $2")
        .bind(user)
        .bind(except)
        .execute(db)
        .await?;
    Ok(())
}

/// Open sessions of one person, with this one first.
pub async fn list(database: &PgPool, user: UserId, this: SessionId) -> Result<Vec<Device>, Error> {
    let devices = sqlx::query_as(
        "select s.id, s.device_label as name, host(s.address) as address, s.created_at as signed_in_at, s.last_seen_at, s.id = $2 as current
         from sessions s join users u on u.id = s.user_id
         where s.user_id = $1 and s.ended_at is null and s.idle_ends_at > now() and s.ends_at > now()
           and s.security_version = u.security_version
         order by current desc, s.last_seen_at desc",
    );
    Ok(devices.bind(user).bind(this).fetch_all(database).await?)
}

/// Returns false for a session that is over or belongs to somebody else.
/// The browser is forgotten too, so its next sign-in counts as a new device.
pub async fn end_one(
    db: &mut PgConnection,
    user: UserId,
    session: SessionId,
    this: SessionId,
) -> Result<bool, Error> {
    let ended = sqlx::query(
        "update sessions set ended_at = now()
         where id = $1 and user_id = $2 and ended_at is null and idle_ends_at > now() and ends_at > now()",
    )
    .bind(session)
    .bind(user)
    .execute(&mut *db)
    .await?;
    if ended.rows_affected() == 0 {
        return Ok(false);
    }
    sqlx::query(
        "delete from known_devices where id = (select device_id from sessions where id = $1)
         and id is distinct from (select device_id from sessions where id = $2)",
    )
    .bind(session)
    .bind(this)
    .execute(db)
    .await?;
    Ok(true)
}

/// Forgets every browser except this one.
pub async fn forget_devices(
    db: &mut PgConnection,
    user: UserId,
    this: SessionId,
) -> Result<(), Error> {
    sqlx::query(
        "delete from known_devices where user_id = $1 and id is distinct from (select device_id from sessions where id = $2)",
    )
    .bind(user)
    .bind(this)
    .execute(db)
    .await?;
    Ok(())
}

pub async fn remember_device(
    db: &mut PgConnection,
    user: UserId,
) -> Result<(DeviceId, Token), Error> {
    let (id, token) = (DeviceId::new(), Token::random()?);
    sqlx::query("insert into known_devices (id, user_id, token_hash) values ($1, $2, $3)")
        .bind(id)
        .bind(user)
        .bind(token.hash().as_slice())
        .execute(db)
        .await?;
    Ok((id, token))
}

/// Whether this browser signed in to this account before.
pub async fn known_device(
    database: &PgPool,
    user: UserId,
    device: Option<&Token>,
) -> Result<Option<DeviceId>, Error> {
    let Some(device) = device else {
        return Ok(None);
    };
    let known =
        sqlx::query_scalar("select id from known_devices where user_id = $1 and token_hash = $2");
    Ok(known
        .bind(user)
        .bind(device.hash().as_slice())
        .fetch_optional(database)
        .await?)
}

pub async fn welcome_device(db: &mut PgConnection, device: DeviceId) -> Result<(), Error> {
    sqlx::query("update known_devices set failures = 0, last_seen_at = now() where id = $1")
        .bind(device)
        .execute(db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct Opened {
    pub email: String,
    pub device_label: String,
    pub address: String,
}

/// What the new device email says.
pub async fn describe(database: &PgPool, session: SessionId) -> Result<Option<Opened>, Error> {
    let opened = sqlx::query_as(
        "select u.email, s.device_label, host(s.address) as address from sessions s join users u on u.id = s.user_id where s.id = $1",
    );
    Ok(opened.bind(session).fetch_optional(database).await?)
}
