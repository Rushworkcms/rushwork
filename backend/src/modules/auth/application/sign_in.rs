use secrecy::SecretString;
use sqlx::PgConnection;
use zeroize::Zeroizing;

use super::email_hash;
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
                ids::{DeviceId, UserId},
                password as rules,
                token::Token,
            },
            dto::{Person, SignIn},
            infrastructure::{
                accounts,
                hasher::StoredHash,
                sessions::{self, NewSession},
                tries, two_step,
            },
        },
    },
    workers::outbox::{self, Mail},
};

/// What the browser gets after a sign-in.
pub struct SignedIn {
    pub person: Person,
    pub session: Token,
    /// Only for a browser that this account has not seen before.
    pub device: Option<Token>,
}

/// After the password.
pub enum Answer {
    SignedIn(Box<SignedIn>),
    /// The value of the challenge cookie. No session exists yet.
    CodeNeeded(Token),
}

/// Cookies the browser already has.
pub struct Before {
    pub session: Option<Token>,
    pub device: Option<Token>,
}

pub async fn sign_in(
    app: &App,
    client: &Client,
    before: Before,
    input: SignIn,
) -> Result<Answer, Error> {
    let mut form = Form::default();
    let email = form.read("email", Email::parse(&input.email));
    let typed = form.read("password", some_password(&input.password));
    let (Some(email), Some(())) = (email, typed) else {
        return Err(form.refuse());
    };

    let hash = email_hash(app, &email);
    let candidate = tries::candidate(&app.database, &email, before.device.as_ref()).await?;
    let known_device = candidate.as_ref().and_then(|found| found.device_id);
    let counted = tries::count(&app.database, hash, known_device).await?;

    // Hashed on every path, so the time says nothing about the account.
    let stored = candidate
        .as_ref()
        .map(|found| (found.user_id.0, &found.hash));
    let password = rules::normalize(&input.password);
    let verdict = app.hasher.verify(password.clone(), stored).await?;

    let (Some(found), Some(counted), true) = (&candidate, counted, verdict.right) else {
        return refuse(app, client, candidate.map(|found| found.user_id)).await;
    };
    if !found.active {
        return refuse(app, client, Some(found.user_id)).await;
    }

    let (user, version) = (found.user_id, found.security_version);
    let outdated = verdict.outdated.then_some((&found.hash, password));
    // Asked after the password only, so nobody learns who uses two-step codes.
    if two_step::is_on(&app.database, user).await? {
        let mut db = app.database.begin().await?;
        tries::take_back(&mut db, hash, counted).await?;
        let challenge = two_step::challenge(&mut db, user, version, known_device).await?;
        db.commit().await?;
        refresh(app, user, outdated).await;
        return Ok(Answer::CodeNeeded(challenge));
    }

    let mut db = app.database.begin().await?;
    tries::clear(&mut db, hash, counted).await?;
    if let Some(old) = &before.session {
        sessions::end(&mut db, old).await?;
    }
    let signed_in = open(app, &mut db, client, user, version, known_device, true).await?;
    audit::record(&mut db, client, Action::SignedIn, Some(user), Some(user)).await?;
    db.commit().await?;
    refresh(app, user, outdated).await;
    Ok(Answer::SignedIn(Box::new(signed_in)))
}

/// Hashes the password again after a change of key or settings.
/// The person gets in either way, so a failure waits for the next sign-in.
async fn refresh(app: &App, user: UserId, outdated: Option<(&StoredHash, Zeroizing<String>)>) {
    let Some((old, password)) = outdated else {
        return;
    };
    if let Ok(new) = app.hasher.hash(password, user.0).await {
        let _ = accounts::refresh_hash(&app.database, user, old, &new).await;
    }
}

async fn refuse<T>(app: &App, client: &Client, account: Option<UserId>) -> Result<T, Error> {
    let mut db = app.database.acquire().await?;
    audit::record(&mut db, client, Action::SignInRefused, None, account).await?;
    Err(Error::SignInFailed)
}

/// Creates the session, and remembers the browser if it is new.
pub async fn open(
    app: &App,
    db: &mut PgConnection,
    client: &Client,
    user: UserId,
    security_version: i32,
    known_device: Option<DeviceId>,
    tell_about_new_device: bool,
) -> Result<SignedIn, Error> {
    let (device, new_device) = match known_device {
        Some(device) => {
            sessions::welcome_device(db, device).await?;
            (device, None)
        }
        None => {
            let (device, token) = sessions::remember_device(db, user).await?;
            (device, Some(token))
        }
    };
    let new = NewSession {
        user,
        security_version,
        device,
        client,
        idle_minutes: app.settings.session_idle_minutes,
        total_hours: app.settings.session_total_hours,
    };
    let (id, session) = sessions::create(db, new).await?;
    if new_device.is_some() && tell_about_new_device {
        outbox::add(db, Mail::NewDevice { session: id }).await?;
    }
    Ok(SignedIn {
        person: accounts::person(db, user, app.settings.two_step_for_everyone).await?,
        session,
        device: new_device,
    })
}

pub async fn sign_out(app: &App, client: &Client, session: Option<Token>) -> Result<(), Error> {
    let Some(session) = session else {
        return Ok(());
    };
    let mut db = app.database.begin().await?;
    if let Some(user) = sessions::end(&mut db, &session).await? {
        audit::record(&mut db, client, Action::SignedOut, Some(user), Some(user)).await?;
    }
    db.commit().await?;
    Ok(())
}

/// Only for signing in. A strict length here would lock out nobody, but would also explain the rules to nobody.
fn some_password(password: &SecretString) -> Result<(), &'static str> {
    use secrecy::ExposeSecret;
    match password.expose_secret().chars().count() {
        0 => Err("required"),
        1..=1024 => Ok(()),
        _ => Err("too_long"),
    }
}
