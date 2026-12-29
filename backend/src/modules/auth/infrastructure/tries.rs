//! Failed sign-ins and wrong two-step codes, counted in PostgreSQL so that they survive a restart and a Redis failure.
//! A try is counted before the password is checked. Many guesses at once, or a closed connection, cannot escape it.

use sqlx::{PgConnection, PgPool};

use super::hasher::StoredHash;
use crate::{
    error::Error,
    modules::auth::domain::{
        fields::Email,
        ids::{DeviceId, UserId},
        token::Token,
    },
};

/// The first pause starts with this failure. It lasts 30 seconds and doubles, up to an hour.
const FREE: i32 = 5;
/// From here on, only a known device or a password reset helps. NIST allows at most 100.
const MOST: i32 = 50;

#[derive(sqlx::FromRow)]
pub struct Candidate {
    pub user_id: UserId,
    pub active: bool,
    pub security_version: i32,
    #[sqlx(flatten)]
    pub hash: StoredHash,
    /// This browser signed in to this account before.
    pub device_id: Option<DeviceId>,
}

pub async fn candidate(
    database: &PgPool,
    email: &Email,
    device: Option<&Token>,
) -> Result<Option<Candidate>, Error> {
    let candidate = sqlx::query_as(
        "select u.id as user_id, u.status = 'active' as active, u.security_version, c.encrypted_hash, c.key_id, d.id as device_id
         from users u join password_credentials c on c.user_id = u.id
         left join known_devices d on d.user_id = u.id and d.token_hash = $2
         where u.email_normalized = $1",
    );
    let device = device.map(|token| token.hash().to_vec());
    Ok(candidate
        .bind(&email.normalized)
        .bind(device)
        .fetch_optional(database)
        .await?)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counted {
    /// On the allowance of a known device, which attackers elsewhere cannot use up.
    OnDevice(DeviceId),
    OnAccount,
}

/// `None` means: refuse, whatever the password is.
pub async fn count(
    database: &PgPool,
    email_hash: [u8; 32],
    device: Option<DeviceId>,
) -> Result<Option<Counted>, Error> {
    if let Some(device) = device {
        let counted = sqlx::query(
            "update known_devices set failures = failures + 1 where id = $1 and failures < $2",
        )
        .bind(device)
        .bind(FREE)
        .execute(database)
        .await?;
        if counted.rows_affected() == 1 {
            return Ok(Some(Counted::OnDevice(device)));
        }
    }
    let counted = sqlx::query(
        "insert into sign_in_failures as f (email_hash, count) values ($1, 1)
         on conflict (email_hash) do update set count = f.count + 1, last_at = now(),
            paused_until = case when f.count + 1 >= $2 then now() + least(30 * power(2, f.count + 1 - $2), 3600) * interval '1 second' end
         where f.count < $3 and (f.paused_until is null or f.paused_until <= now())",
    )
    .bind(email_hash.as_slice())
    .bind(FREE)
    .bind(MOST)
    .execute(database)
    .await?;
    Ok((counted.rows_affected() == 1).then_some(Counted::OnAccount))
}

/// After the right password. A known device clears only its own count, so an attack elsewhere stays blocked.
pub async fn clear(
    db: &mut PgConnection,
    email_hash: [u8; 32],
    counted: Counted,
) -> Result<(), Error> {
    if counted == Counted::OnAccount {
        forget(db, email_hash).await?;
    }
    Ok(())
}

/// The password was right but the sign-in is not done. Takes back this one try and keeps all others,
/// so knowing the password does not give anybody endless tries at the code.
pub async fn take_back(
    db: &mut PgConnection,
    email_hash: [u8; 32],
    counted: Counted,
) -> Result<(), Error> {
    match counted {
        Counted::OnDevice(device) => {
            sqlx::query(
                "update known_devices set failures = failures - 1 where id = $1 and failures > 0",
            )
            .bind(device)
            .execute(db)
            .await?
        }
        Counted::OnAccount => {
            sqlx::query("update sign_in_failures set count = count - 1, paused_until = null where email_hash = $1 and count > 0")
                .bind(email_hash.as_slice())
                .execute(db)
                .await?
        }
    };
    Ok(())
}

pub async fn forget(db: &mut PgConnection, email_hash: [u8; 32]) -> Result<(), Error> {
    sqlx::query("delete from sign_in_failures where email_hash = $1")
        .bind(email_hash.as_slice())
        .execute(db)
        .await?;
    Ok(())
}
