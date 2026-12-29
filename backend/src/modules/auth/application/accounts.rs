use secrecy::ExposeSecret;

use super::{
    is_right, link_token, new_password,
    sign_in::{self, SignedIn},
};
use crate::{
    App,
    error::Error,
    form::Form,
    middleware::{client::Client, limiter::HOUR},
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                fields::{self, Email},
                ids::UserId,
                typed_code,
            },
            dto::{Register, Setup, TokenAndPassword},
            infrastructure::{
                accounts::{self, NewUser},
                links::{self, Purpose},
            },
        },
        installation,
    },
    workers::outbox::{self, Mail},
};

/// Creates the first owner. The page closes for good afterwards.
pub async fn set_up(app: &App, client: &Client, input: Setup) -> Result<SignedIn, Error> {
    let installation = installation::read(&app.database).await?;
    if installation.set_up {
        return Err(Error::NotFound);
    }
    let code = typed_code::hash(input.setup_code.expose_secret());
    match installation::setup_code_is_right(&app.database, code).await? {
        Some(true) => {}
        Some(false) => return Err(Error::SetupCodeInvalid),
        None => return Err(Error::NotFound),
    }

    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let email = form.read("email", Email::parse(&input.email));
    let password = new_password(
        app,
        &installation.public_name,
        &input.password,
        &[&input.name, &input.email],
    )
    .await;
    let password = form.read("password", password);
    let (Some(name), Some(email), Some(password)) = (name, email, password) else {
        return Err(form.refuse());
    };

    let user = UserId::new();
    let hash = app.hasher.hash(password, user.0).await?;
    let mut db = app.database.begin().await?;
    if !installation::finish_setup(&mut db, code).await? {
        return Err(Error::NotFound);
    }
    let new = NewUser {
        id: user,
        name: &name,
        email: &email,
        hash: &hash,
        installation_owner: true,
        email_confirmed: false,
    };
    if !accounts::create(&mut db, new).await? {
        return Err(Error::Internal);
    }
    let link = links::prepare(&mut db, user, Purpose::ConfirmEmail, None).await?;
    outbox::add(&mut db, Mail::ConfirmAddress { link }).await?;
    audit::record(
        &mut db,
        client,
        Action::InstallationSetUp,
        Some(user),
        Some(user),
    )
    .await?;
    let signed_in = sign_in::open(app, &mut db, client, user, 1, None, false).await?;
    db.commit().await?;
    Ok(signed_in)
}

/// The answer never shows whether the address has an account. Only its mailbox gets to know.
pub async fn register(app: &App, input: Register) -> Result<(), Error> {
    let installation = installation::read(&app.database).await?;
    if !installation::registration_open(app, &installation) {
        return Err(Error::RegistrationClosed);
    }
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let email = form.read("email", Email::parse(&input.email));
    let password = new_password(
        app,
        &installation.public_name,
        &input.password,
        &[&input.name, &input.email],
    )
    .await;
    let password = form.read("password", password);
    let (Some(name), Some(email), Some(password)) = (name, email, password) else {
        return Err(form.refuse());
    };

    let id = UserId::new();
    let hash = app.hasher.hash(password, id.0).await?;
    let taken = accounts::find(&app.database, &email).await?;
    let quiet = !may_send(app, "mail-confirm", &email).await;

    let mut db = app.database.begin().await?;
    let mail = match taken {
        Some(user) => Mail::AlreadyHaveAccount { user },
        None => {
            accounts::save_registration(&mut db, id.0, &name, &email, &hash).await?;
            Mail::ConfirmRegistration { registration: id.0 }
        }
    };
    outbox::add(&mut db, if quiet { Mail::Nothing } else { mail }).await?;
    db.commit().await?;
    Ok(())
}

pub async fn resend_confirmation(app: &App, email: &str) -> Result<(), Error> {
    let mut form = Form::default();
    let Some(email) = form.read("email", Email::parse(email)) else {
        return Err(form.refuse());
    };
    let registration = accounts::newest_registration(&app.database, &email).await?;
    let unconfirmed = accounts::find_unconfirmed(&app.database, &email).await?;
    let may_send = may_send(app, "mail-confirm", &email).await;

    let mut db = app.database.begin().await?;
    let mail = match (may_send, unconfirmed, registration) {
        (true, Some(user), _) => {
            links::cancel(&mut db, user, &[Purpose::ConfirmEmail]).await?;
            Mail::ConfirmAddress {
                link: links::prepare(&mut db, user, Purpose::ConfirmEmail, None).await?,
            }
        }
        (true, None, Some(registration)) => Mail::ConfirmRegistration { registration },
        _ => Mail::Nothing,
    };
    outbox::add(&mut db, mail).await?;
    db.commit().await?;
    Ok(())
}

/// Needs the link and the password chosen before. With the link alone, the owner of the mailbox
/// could be tricked into activating an account whose password an attacker knows.
pub async fn confirm(app: &App, client: &Client, input: TokenAndPassword) -> Result<(), Error> {
    let token = link_token(&input.token)?;
    app.limit("confirm-token", &token.text(), 10, HOUR).await?;

    if let Some(waiting) = accounts::find_registration(&app.database, token.hash()).await? {
        if !is_right(app, waiting.id, &waiting.hash, &input.password).await? {
            return Err(Error::SignInFailed);
        }
        let email = Email::parse(&waiting.email).map_err(|_| Error::Internal)?;
        let user = UserId(waiting.id);
        let mut db = app.database.begin().await?;
        let new = NewUser {
            id: user,
            name: &waiting.name,
            email: &email,
            hash: &waiting.hash,
            installation_owner: false,
            email_confirmed: true,
        };
        let won = accounts::use_registration(&mut db, token.hash()).await?
            && accounts::create(&mut db, new).await?;
        if !won {
            return Err(Error::LinkInvalid);
        }
        accounts::forget_registrations(&mut db, &email).await?;
        audit::record(
            &mut db,
            client,
            Action::AccountCreated,
            Some(user),
            Some(user),
        )
        .await?;
        db.commit().await?;
        return Ok(());
    }

    let holder = links::find(&app.database, Purpose::ConfirmEmail, &token)
        .await?
        .ok_or(Error::LinkInvalid)?;
    if !is_right(app, holder.user_id.0, &holder.hash, &input.password).await? {
        return Err(Error::SignInFailed);
    }
    let mut db = app.database.begin().await?;
    links::use_up(&mut db, Purpose::ConfirmEmail, &token)
        .await?
        .ok_or(Error::LinkInvalid)?;
    accounts::confirm_email(&mut db, holder.user_id).await?;
    audit::record(
        &mut db,
        client,
        Action::EmailConfirmed,
        Some(holder.user_id),
        Some(holder.user_id),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

pub async fn rename(app: &App, client: &Client, user: UserId, name: &str) -> Result<(), Error> {
    let mut form = Form::default();
    let Some(name) = form.read("name", fields::name(name)) else {
        return Err(form.refuse());
    };
    let mut db = app.database.begin().await?;
    accounts::rename(&mut db, user, &name).await?;
    audit::record(
        &mut db,
        client,
        Action::AccountRenamed,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(())
}

/// At most 3 messages an hour to one address, so nobody can fill a stranger's mailbox. The answer stays the same.
pub(super) async fn may_send(app: &App, name: &'static str, email: &Email) -> bool {
    app.within(name, &email.normalized, 3, HOUR).await.is_ok()
}
