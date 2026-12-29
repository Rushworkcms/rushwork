use secrecy::SecretString;

use super::{check_password, link_token};
use crate::{
    App,
    error::Error,
    form::Form,
    middleware::{client::Client, limiter::DAY},
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                fields::Email,
                ids::{SessionId, UserId},
                token::Token,
            },
            dto::ChangeEmail,
            infrastructure::{
                accounts,
                links::{self, Purpose},
                sessions,
            },
        },
    },
    workers::outbox::{self, Mail},
};

const CHANGE: &[Purpose] = &[Purpose::ChangeEmail, Purpose::StopChange];

/// Nothing changes yet. The new address gets a link to confirm, the old one a warning with a link to stop it.
pub async fn ask(
    app: &App,
    client: &Client,
    user: UserId,
    input: ChangeEmail,
) -> Result<(), Error> {
    let current = accounts::read(&app.database, user).await?.email;
    let mut form = Form::default();
    let wanted = Email::parse(&input.new_email).and_then(|email| {
        let same =
            Email::parse(&current).is_ok_and(|current| current.normalized == email.normalized);
        if same { Err("same_email") } else { Ok(email) }
    });
    let Some(wanted) = form.read("new_email", wanted) else {
        return Err(form.refuse());
    };
    check_password(app, user, &input.current_password).await?;
    app.limit("change-email", &user.0.to_string(), 3, DAY)
        .await?;

    let mut db = app.database.begin().await?;
    links::cancel(&mut db, user, CHANGE).await?;
    let change = links::prepare(&mut db, user, Purpose::ChangeEmail, Some(&wanted)).await?;
    let stop = links::prepare(&mut db, user, Purpose::StopChange, None).await?;
    outbox::add(&mut db, Mail::ConfirmNewAddress { link: change }).await?;
    outbox::add(&mut db, Mail::EmailChangeWarning { link: stop }).await?;
    audit::record(
        &mut db,
        client,
        Action::EmailChangeRequested,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

/// Needs the link and the session, so a link sent to a mistyped address gives its reader nothing.
pub async fn confirm(
    app: &App,
    client: &Client,
    user: UserId,
    session: SessionId,
    token: &SecretString,
) -> Result<Token, Error> {
    let token = link_token(token)?;
    let mut db = app.database.begin().await?;
    let used = links::use_up(&mut db, Purpose::ChangeEmail, &token).await?;
    let (Some(used), true) = (
        &used,
        used.as_ref().is_some_and(|used| used.user_id == user),
    ) else {
        return Err(Error::LinkInvalid);
    };
    let email = used.new_email().ok_or(Error::Internal)?;
    if !accounts::change_email(&mut db, user, &email).await? {
        return Err(Error::LinkInvalid);
    }
    accounts::forget_registrations(&mut db, &email).await?;
    let version = accounts::raise_security_version(&mut db, user).await?;
    sessions::end_all(&mut db, user, Some(session)).await?;
    let renewed = sessions::renew(&mut db, session, version).await?;
    links::cancel(
        &mut db,
        user,
        &[Purpose::StopChange, Purpose::Reset, Purpose::ConfirmEmail],
    )
    .await?;
    audit::record(
        &mut db,
        client,
        Action::EmailChanged,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(renewed)
}

/// From the warning, by whoever reads the old mailbox.
pub async fn stop_by_link(app: &App, client: &Client, token: &SecretString) -> Result<(), Error> {
    let token = link_token(token)?;
    let mut db = app.database.begin().await?;
    let used = links::use_up(&mut db, Purpose::StopChange, &token)
        .await?
        .ok_or(Error::LinkInvalid)?;
    links::cancel(&mut db, used.user_id, CHANGE).await?;
    audit::record(
        &mut db,
        client,
        Action::EmailChangeStopped,
        None,
        Some(used.user_id),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

/// From the profile page.
pub async fn stop(app: &App, client: &Client, user: UserId) -> Result<(), Error> {
    let mut db = app.database.begin().await?;
    if links::cancel(&mut db, user, CHANGE).await? > 0 {
        audit::record(
            &mut db,
            client,
            Action::EmailChangeStopped,
            Some(user),
            Some(user),
        )
        .await?;
    }
    db.commit().await?;
    Ok(())
}
