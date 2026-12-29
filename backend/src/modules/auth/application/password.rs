use super::{accounts::may_send, check_password, email_hash, link_token, new_password};
use crate::{
    App,
    error::Error,
    form::Form,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                fields::Email,
                ids::{SessionId, UserId},
                token::Token,
            },
            dto::{ChangePassword, TokenAndPassword},
            infrastructure::{
                accounts,
                links::{self, Purpose},
                sessions, tries,
            },
        },
        installation,
    },
    workers::outbox::{self, Mail},
};

const EVERY_LINK: &[Purpose] = &[Purpose::Reset, Purpose::ChangeEmail, Purpose::StopChange];

/// Does the same work for an unknown address, down to the rows it writes.
pub async fn forgot(app: &App, client: &Client, email: &str) -> Result<(), Error> {
    let mut form = Form::default();
    let Some(email) = form.read("email", Email::parse(email)) else {
        return Err(form.refuse());
    };
    let account = accounts::find_reachable(&app.database, &email).await?;
    let may_send = may_send(app, "mail-reset", &email).await;

    let mut db = app.database.begin().await?;
    let mail = match account {
        Some(user) if may_send => Mail::Reset { user },
        _ => Mail::Nothing,
    };
    outbox::add(&mut db, mail).await?;
    audit::record(
        &mut db,
        client,
        Action::PasswordResetRequested,
        None,
        account,
    )
    .await?;
    db.commit().await?;
    Ok(())
}

/// Proves the mailbox and nothing more, so it never signs anyone in.
pub async fn reset(app: &App, client: &Client, input: TokenAndPassword) -> Result<(), Error> {
    let token = link_token(&input.token)?;
    let holder = links::find(&app.database, Purpose::Reset, &token)
        .await?
        .ok_or(Error::LinkInvalid)?;

    // Checked first, so a refused password does not use up the link.
    let site = installation::read(&app.database).await?.public_name;
    let mut form = Form::default();
    let password = new_password(app, &site, &input.password, &[&holder.name, &holder.email]).await;
    let Some(password) = form.read("password", password) else {
        return Err(form.refuse());
    };
    let hash = app.hasher.hash(password, holder.user_id.0).await?;
    let email = Email::parse(&holder.email).map_err(|_| Error::Internal)?;

    let mut db = app.database.begin().await?;
    links::use_up(&mut db, Purpose::Reset, &token)
        .await?
        .ok_or(Error::LinkInvalid)?;
    accounts::replace_password(&mut db, holder.user_id, &hash).await?;
    sessions::end_all(&mut db, holder.user_id, None).await?;
    links::cancel(&mut db, holder.user_id, EVERY_LINK).await?;
    tries::forget(&mut db, email_hash(app, &email)).await?;
    outbox::add(
        &mut db,
        Mail::PasswordChanged {
            user: holder.user_id,
            device: client.device.clone(),
        },
    )
    .await?;
    audit::record(
        &mut db,
        client,
        Action::PasswordReset,
        None,
        Some(holder.user_id),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

/// Other devices are signed out. This one stays, with a new session value.
pub async fn change(
    app: &App,
    client: &Client,
    user: UserId,
    session: SessionId,
    input: ChangePassword,
) -> Result<Token, Error> {
    check_password(app, user, &input.current_password).await?;

    let account = accounts::read(&app.database, user).await?;
    let site = installation::read(&app.database).await?.public_name;
    let mut form = Form::default();
    let password = new_password(
        app,
        &site,
        &input.new_password,
        &[&account.name, &account.email],
    )
    .await;
    let Some(password) = form.read("new_password", password) else {
        return Err(form.refuse());
    };
    let hash = app.hasher.hash(password, user.0).await?;

    let mut db = app.database.begin().await?;
    let version = accounts::replace_password(&mut db, user, &hash).await?;
    sessions::end_all(&mut db, user, Some(session)).await?;
    // If a reset ended this session while the password was hashed, this fails and nothing is saved.
    let token = sessions::renew(&mut db, session, version).await?;
    links::cancel(&mut db, user, EVERY_LINK).await?;
    outbox::add(
        &mut db,
        Mail::PasswordChanged {
            user,
            device: client.device.clone(),
        },
    )
    .await?;
    audit::record(
        &mut db,
        client,
        Action::PasswordChanged,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(token)
}
