use secrecy::{ExposeSecret, SecretString};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;

use super::{
    check_password, email_hash,
    sign_in::{self, Before, SignedIn},
};
use crate::{
    App,
    error::Error,
    middleware::{client::Client, limiter::DAY},
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                app_secret::AppSecret,
                fields::Email,
                ids::{SessionId, UserId},
                token::Token,
                typed_code,
            },
            dto::{CheckAgain, NewApp, RecoveryCodes},
            infrastructure::{
                accounts, sessions, tries,
                two_step::{self as store, Stored, TRIES},
            },
        },
        installation, projects,
    },
    workers::outbox::{self, Mail, TwoStepChange},
};

const RECOVERY_CODES: usize = 10;

/// What a person typed as their second step.
pub enum Code {
    /// From the authenticator app.
    App(SecretString),
    Recovery(SecretString),
}

impl Code {
    /// For a field that takes both. An app never shows letters, and a recovery code is never this short.
    fn either(typed: SecretString) -> Self {
        let length = typed.expose_secret().split_whitespace().map(str::len).sum();
        if (0..=6usize).contains(&length) {
            Self::App(typed)
        } else {
            Self::Recovery(typed)
        }
    }
}

/// Checks a code and uses it up. Call it in the transaction of what the code allows,
/// so a code is spent only when that really happens.
async fn use_up(
    app: &App,
    db: &mut PgConnection,
    user: UserId,
    code: &Code,
) -> Result<bool, Error> {
    match code {
        Code::App(typed) => {
            let Some(active) = store::active(db, user).await? else {
                return Ok(false);
            };
            let Some(step) = step_of(app, user, &active, typed)? else {
                return Ok(false);
            };
            store::use_step(db, active.id, step).await
        }
        Code::Recovery(typed) => {
            store::use_recovery_code(db, user, typed_code::hash(typed.expose_secret())).await
        }
    }
}

fn step_of(
    app: &App,
    user: UserId,
    stored: &Stored,
    typed: &SecretString,
) -> Result<Option<i64>, Error> {
    let opened = app.two_step.open(&stored.encrypted_secret, user.0);
    let Some(secret) = opened.and_then(|bytes| AppSecret::from_bytes(&bytes)) else {
        tracing::error!(
            key_id = stored.key_id,
            "An authenticator secret cannot be opened with the key in use"
        );
        return Ok(None);
    };
    let now = u64::try_from(OffsetDateTime::now_utc().unix_timestamp());
    secret.step_of(typed.expose_secret(), now.map_err(|_| Error::Internal)?)
}

/// The second half of a sign-in. Only here does an unfinished attempt become a session.
pub async fn finish_sign_in(
    app: &App,
    client: &Client,
    challenge: Option<Token>,
    before: Before,
    code: Code,
) -> Result<SignedIn, Error> {
    let token = challenge.ok_or(Error::AttemptOver)?;
    let challenge = store::try_challenge(&app.database, &token)
        .await?
        .ok_or(Error::AttemptOver)?;
    let (user, device) = (challenge.user_id, challenge.device_id);
    // The same count as wrong passwords. Five tries per attempt alone would allow endless attempts.
    let email = Email::parse(&challenge.email).map_err(|_| Error::Internal)?;
    let hash = email_hash(app, &email);
    let counted = tries::count(&app.database, hash, device)
        .await?
        .ok_or(Error::AttemptOver)?;

    let mut db = app.database.begin().await?;
    let right = use_up(app, &mut db, user, &code).await?
        && store::finish_challenge(&mut db, challenge.id).await?;
    if !right {
        db.rollback().await?;
        return refuse(app, client, user, challenge.failures >= TRIES).await;
    }
    tries::clear(&mut db, hash, counted).await?;
    if let Some(old) = &before.session {
        sessions::end(&mut db, old).await?;
    }
    let version = challenge.security_version;
    let signed_in = sign_in::open(app, &mut db, client, user, version, device, true).await?;
    let action = match code {
        Code::App(_) => Action::SignedInWithCode,
        Code::Recovery(_) => {
            tell(&mut db, client, user, TwoStepChange::RecoveryCodeUsed).await?;
            Action::SignedInWithRecoveryCode
        }
    };
    audit::record(&mut db, client, action, Some(user), Some(user)).await?;
    db.commit().await?;
    Ok(signed_in)
}

async fn refuse<T>(app: &App, client: &Client, user: UserId, last: bool) -> Result<T, Error> {
    let tell_owner = last
        && app
            .within("mail-codes", &user.0.to_string(), 3, DAY)
            .await
            .is_ok();
    let mut db = app.database.begin().await?;
    if tell_owner {
        tell(&mut db, client, user, TwoStepChange::CodesRefused).await?;
    }
    audit::record(&mut db, client, Action::CodeRefused, None, Some(user)).await?;
    db.commit().await?;
    Err(if last {
        Error::AttemptOver
    } else {
        Error::CodeInvalid
    })
}

async fn tell(
    db: &mut PgConnection,
    client: &Client,
    user: UserId,
    change: TwoStepChange,
) -> Result<(), Error> {
    let device = client.device.clone();
    let mail = Mail::TwoStep {
        user,
        change,
        device,
    };
    outbox::add(db, mail).await
}

/// Asks for the password, and the code where there is one, before a sensitive change.
/// One answer for both, so it does not say which of the two was wrong.
pub async fn check_again(
    app: &App,
    client: &Client,
    user: UserId,
    session: SessionId,
    security_version: i32,
    input: CheckAgain,
) -> Result<Token, Error> {
    let code = input.code.map(Code::either);
    let right = match check_password(app, user, &input.password).await {
        Ok(()) => true,
        Err(Error::SignInFailed) => false,
        Err(other) => return Err(other),
    };

    let mut db = app.database.begin().await?;
    // Asked only after the password was right, so a wrong password uses up no code.
    let right = right
        && match (store::active(&mut db, user).await?, &code) {
            (None, _) => true,
            (Some(_), Some(code)) => use_up(app, &mut db, user, code).await?,
            (Some(_), None) => false,
        };
    if !right {
        db.rollback().await?;
        let mut db = app.database.acquire().await?;
        audit::record(
            &mut db,
            client,
            Action::CheckRefused,
            Some(user),
            Some(user),
        )
        .await?;
        return Err(Error::SignInFailed);
    }
    let token = sessions::renew(&mut db, session, security_version).await?;
    sessions::mark_checked(&mut db, session).await?;
    if let Some(Code::Recovery(_)) = code {
        tell(&mut db, client, user, TwoStepChange::RecoveryCodeUsed).await?;
    }
    audit::record(
        &mut db,
        client,
        Action::CheckedAgain,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(token)
}

/// Makes a new secret. An app that is in use keeps working until the new one has shown a right code.
pub async fn add_app(app: &App, user: UserId) -> Result<NewApp, Error> {
    let site = installation::read(&app.database).await?.public_name;
    let account = accounts::read(&app.database, user).await?.email;
    let secret = AppSecret::random()?;
    let sealed = app.two_step.seal(secret.bytes(), user.0)?;
    let mut db = app.database.acquire().await?;
    store::prepare(&mut db, user, &sealed, &app.two_step.id).await?;

    let picture = secret.picture(&site, &account)?;
    Ok(NewApp {
        key: secret.key(),
        picture: picture.path,
        picture_size: picture.size,
    })
}

/// The first right code turns the app on. Every other device is signed out.
pub async fn confirm_app(
    app: &App,
    client: &Client,
    user: UserId,
    session: SessionId,
    code: &SecretString,
) -> Result<(Token, RecoveryCodes), Error> {
    let waiting = store::try_waiting(&app.database, user)
        .await?
        .ok_or(Error::AttemptOver)?;
    let Some(step) = step_of(app, user, &waiting, code)? else {
        return Err(Error::CodeInvalid);
    };

    let mut db = app.database.begin().await?;
    let change = match store::active(&mut db, user).await? {
        Some(_) => (TwoStepChange::AppReplaced, Action::TwoStepAppReplaced),
        None => (TwoStepChange::TurnedOn, Action::TwoStepTurnedOn),
    };
    if !store::activate(&mut db, user, waiting.id, step).await? {
        return Err(Error::AttemptOver);
    }
    let codes = new_recovery_codes(&mut db, user).await?;
    let token = only_this_session(&mut db, user, session).await?;
    sessions::mark_checked(&mut db, session).await?;
    tell(&mut db, client, user, change.0).await?;
    audit::record(&mut db, client, change.1, Some(user), Some(user)).await?;
    db.commit().await?;
    Ok((token, codes))
}

async fn new_recovery_codes(db: &mut PgConnection, user: UserId) -> Result<RecoveryCodes, Error> {
    let recovery_codes = (0..RECOVERY_CODES)
        .map(|_| typed_code::recovery())
        .collect::<Result<Vec<_>, _>>()?;
    let hashes = recovery_codes
        .iter()
        .map(|code| typed_code::hash(code).to_vec())
        .collect();
    store::replace_recovery_codes(db, user, hashes).await?;
    Ok(RecoveryCodes { recovery_codes })
}

/// Also ends every sign-in that still waits for a code.
async fn only_this_session(
    db: &mut PgConnection,
    user: UserId,
    session: SessionId,
) -> Result<Token, Error> {
    let version = accounts::raise_security_version(db, user).await?;
    sessions::end_all(db, user, Some(session)).await?;
    sessions::renew(db, session, version).await
}

pub async fn renew_recovery_codes(
    app: &App,
    client: &Client,
    user: UserId,
) -> Result<RecoveryCodes, Error> {
    let mut db = app.database.begin().await?;
    if store::active(&mut db, user).await?.is_none() {
        return Err(Error::NotFound);
    }
    let codes = new_recovery_codes(&mut db, user).await?;
    tell(&mut db, client, user, TwoStepChange::CodesRenewed).await?;
    audit::record(
        &mut db,
        client,
        Action::RecoveryCodesRenewed,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(codes)
}

/// By the setting of the server, for its owner, and by a role in any project.
pub async fn is_required(app: &App, user: UserId) -> Result<bool, Error> {
    Ok(app.settings.two_step_for_everyone
        || store::is_required(&app.database, user).await?
        || projects::access::role_needs_two_step(&app.database, user).await?)
}

pub async fn turn_off(
    app: &App,
    client: &Client,
    user: UserId,
    session: SessionId,
) -> Result<Token, Error> {
    if is_required(app, user).await? {
        return Err(Error::RequiredByRole);
    }
    let mut db = app.database.begin().await?;
    if !store::turn_off(&mut db, user).await? {
        return Err(Error::NotFound);
    }
    let token = only_this_session(&mut db, user, session).await?;
    tell(&mut db, client, user, TwoStepChange::TurnedOff).await?;
    audit::record(
        &mut db,
        client,
        Action::TwoStepTurnedOff,
        Some(user),
        Some(user),
    )
    .await?;
    db.commit().await?;
    Ok(token)
}

/// For somebody who lost the phone and the recovery codes. Only a command on the server reaches this,
/// because a way to do it from the browser would be the way around it. Returns false when there was nothing to remove.
pub async fn reset_on_server(
    database: &PgPool,
    client: &Client,
    email: &str,
) -> Result<bool, Error> {
    let email = Email::parse(email).map_err(|_| Error::NotFound)?;
    let user = accounts::find(database, &email)
        .await?
        .ok_or(Error::NotFound)?;
    let mut db = database.begin().await?;
    if !store::turn_off(&mut db, user).await? {
        return Ok(false);
    }
    accounts::raise_security_version(&mut db, user).await?;
    sessions::end_all(&mut db, user, None).await?;
    tell(&mut db, client, user, TwoStepChange::ResetOnServer).await?;
    audit::record(&mut db, client, Action::TwoStepReset, None, Some(user)).await?;
    db.commit().await?;
    Ok(true)
}
