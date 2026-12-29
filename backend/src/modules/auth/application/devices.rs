use sqlx::PgPool;

use crate::{
    App,
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                fields::Email,
                ids::{SessionId, UserId},
            },
            infrastructure::{accounts, sessions},
        },
    },
};

/// Somebody else's session and one that never existed give the same answer.
pub async fn sign_out_one(
    app: &App,
    client: &Client,
    user: UserId,
    this: SessionId,
    session: SessionId,
) -> Result<(), Error> {
    let mut db = app.database.begin().await?;
    if !sessions::end_one(&mut db, user, session, this).await? {
        return Err(Error::NotFound);
    }
    audit::record(
        &mut db,
        client,
        Action::DeviceSignedOut,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

pub async fn sign_out_others(
    app: &App,
    client: &Client,
    user: UserId,
    this: SessionId,
) -> Result<(), Error> {
    let mut db = app.database.begin().await?;
    sessions::end_all(&mut db, user, Some(this)).await?;
    sessions::forget_devices(&mut db, user, this).await?;
    audit::record(
        &mut db,
        client,
        Action::OtherDevicesSignedOut,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

/// Ends every session of one account. Only a command on the server reaches this and `set_open`.
pub async fn sign_out_on_server(
    database: &PgPool,
    client: &Client,
    email: &str,
) -> Result<(), Error> {
    let email = Email::parse(email).map_err(|_| Error::NotFound)?;
    let mut db = database.begin().await?;
    let user = accounts::find(&mut *db, &email)
        .await?
        .ok_or(Error::NotFound)?;
    accounts::raise_security_version(&mut db, user).await?;
    sessions::end_all(&mut db, user, None).await?;
    audit::record(&mut db, client, Action::SignedOutOnServer, None, Some(user)).await?;
    Ok(db.commit().await?)
}

/// Closes an account or opens it again. A closed one cannot sign in, reset its password or join a project.
/// Returns false when it already was that way.
pub async fn set_open(
    database: &PgPool,
    client: &Client,
    email: &str,
    open: bool,
) -> Result<bool, Error> {
    let email = Email::parse(email).map_err(|_| Error::NotFound)?;
    let user = accounts::find(database, &email)
        .await?
        .ok_or(Error::NotFound)?;
    // Nobody could let this person in again.
    if !open && accounts::runs_the_server(database, user).await? {
        return Err(Error::Conflict(
            "server_owner",
            "The owner of this server cannot be suspended.",
        ));
    }
    let mut db = database.begin().await?;
    if !accounts::set_open(&mut db, user, open).await? {
        return Ok(false);
    }
    accounts::raise_security_version(&mut db, user).await?;
    sessions::end_all(&mut db, user, None).await?;
    let action = if open {
        Action::AccountOpened
    } else {
        Action::AccountSuspended
    };
    audit::record(&mut db, client, action, None, Some(user)).await?;
    db.commit().await?;
    Ok(true)
}
