//! Passkeys. The device checks its owner with a PIN, a finger or a face, and the server insists on that.
//! So one passkey is worth the password and the two-step code together.

use webauthn_rs::prelude::{
    CreationChallengeResponse, DiscoverableAuthentication, PasskeyRegistration,
    RequestChallengeResponse, Webauthn,
};
use webauthn_rs_proto::{
    AllowCredentials, PublicKeyCredential, RegisterPublicKeyCredential, ResidentKeyRequirement,
};

use super::sign_in::{self, Before, SignedIn};
use crate::{
    App,
    error::Error,
    form::Form,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                fields,
                ids::{PasskeyId, SessionId, UserId},
                token::Token,
            },
            infrastructure::{
                accounts,
                passkeys::{self as store, Purpose},
                sessions,
            },
        },
    },
    workers::outbox::{self, AccessChange, Mail},
};

/// Browsers offer passkeys only where the address has a name. `http://127.0.0.1` has none.
fn possible(app: &App) -> Result<&Webauthn, Error> {
    app.passkeys.as_deref().ok_or(Error::NotFound)
}

fn broken(error: webauthn_rs::prelude::WebauthnError) -> Error {
    tracing::error!(%error, "A passkey question could not be made");
    Error::Internal
}

/// `session` when somebody who is signed in proves it again, and empty for a sign-in.
pub async fn ask(
    app: &App,
    session: Option<(SessionId, UserId)>,
) -> Result<(RequestChallengeResponse, Token), Error> {
    let (mut question, state) = possible(app)?
        .start_discoverable_authentication()
        .map_err(broken)?;
    let purpose = match session {
        Some((_, user)) => {
            // Only so that the browser offers the right ones. Whose it is gets checked with the answer.
            question.public_key.allow_credentials = store::keys_of(&app.database, user)
                .await?
                .iter()
                .map(|key| AllowCredentials {
                    type_: "public-key".into(),
                    id: key.cred_id().clone(),
                    transports: None,
                })
                .collect();
            Purpose::Check
        }
        None => Purpose::SignIn,
    };
    let session = session.map(|(session, _)| session);
    let token = store::ask(&app.database, purpose, session, state).await?;
    Ok((question, token))
}

struct Proven {
    found: store::Found,
}

/// One answer for everything that can be wrong. The log says no more than the kind of problem.
async fn prove(
    app: &App,
    client: &Client,
    state: DiscoverableAuthentication,
    answer: &PublicKeyCredential,
    expected: Option<UserId>,
) -> Result<Proven, Error> {
    let webauthn = possible(app)?;
    let mut account = expected;
    if let Ok((user, credential)) = webauthn.identify_discoverable_authentication(answer)
        && expected.is_none_or(|expected| expected.0 == user)
        && let Some(mut found) = store::find(&app.database, UserId(user), credential).await?
    {
        account = Some(found.user_id);
        let result =
            webauthn.finish_discoverable_authentication_v2(answer, state, &found.passkey.0);
        match result {
            Ok(result) if result.user_verified() && found.active => {
                found.passkey.0.update_credential(&result);
                return Ok(Proven { found });
            }
            Ok(_) => {}
            Err(error) => tracing::info!(%error, "A passkey was refused"),
        }
    }
    let action = match expected {
        Some(_) => Action::CheckRefused,
        None => Action::SignInRefused,
    };
    let mut db = app.database.acquire().await?;
    audit::record(&mut db, client, action, expected, account).await?;
    Err(Error::PasskeyRefused)
}

pub async fn sign_in(
    app: &App,
    client: &Client,
    asked: Option<Token>,
    before: Before,
    answer: &PublicKeyCredential,
) -> Result<SignedIn, Error> {
    let state = store::take(&app.database, asked, Purpose::SignIn, None).await?;
    let Proven { found } = prove(app, client, state, answer, None).await?;
    let user = found.user_id;
    let device = sessions::known_device(&app.database, user, before.device.as_ref()).await?;

    let mut db = app.database.begin().await?;
    // Removed in this very moment.
    if !store::used(&mut db, found.id, &found.passkey.0).await? {
        return Err(Error::PasskeyRefused);
    }
    if let Some(old) = &before.session {
        sessions::end(&mut db, old).await?;
    }
    let version = found.security_version;
    let signed_in = sign_in::open(app, &mut db, client, user, version, device, true).await?;
    let action = Action::SignedInWithPasskey;
    audit::record(&mut db, client, action, Some(user), Some(user)).await?;
    db.commit().await?;
    Ok(signed_in)
}

/// Instead of the password and the code, before a sensitive change.
pub async fn check_again(
    app: &App,
    client: &Client,
    asked: Option<Token>,
    user: UserId,
    session: SessionId,
    security_version: i32,
    answer: &PublicKeyCredential,
) -> Result<Token, Error> {
    let state = store::take(&app.database, asked, Purpose::Check, Some(session)).await?;
    let Proven { found } = prove(app, client, state, answer, Some(user)).await?;
    let mut db = app.database.begin().await?;
    if !store::used(&mut db, found.id, &found.passkey.0).await? {
        return Err(Error::PasskeyRefused);
    }
    let token = sessions::renew(&mut db, session, security_version).await?;
    sessions::mark_checked(&mut db, session).await?;
    let user = Some(user);
    audit::record(&mut db, client, Action::CheckedAgain, user, user).await?;
    db.commit().await?;
    Ok(token)
}

pub async fn prepare(
    app: &App,
    user: UserId,
    session: SessionId,
) -> Result<(CreationChallengeResponse, Token), Error> {
    let known = store::keys_of(&app.database, user).await?;
    if i64::try_from(known.len()).is_ok_and(|count| count >= store::MOST) {
        return Err(too_many());
    }
    let known = known.iter().map(|key| key.cred_id().clone()).collect();
    let account = accounts::read(&app.database, user).await?;
    let (mut question, state) = possible(app)?
        .start_passkey_registration(user.0, &account.email, &account.name, Some(known))
        .map_err(broken)?;
    // The device must keep the passkey itself. Otherwise nobody could sign in without typing an address first.
    if let Some(wanted) = &mut question.public_key.authenticator_selection {
        wanted.resident_key = Some(ResidentKeyRequirement::Required);
        wanted.require_resident_key = true;
    }
    let token = store::ask(&app.database, Purpose::Add, Some(session), state).await?;
    Ok((question, token))
}

const fn too_many() -> Error {
    Error::Conflict(
        "too_many",
        "An account can have 10 passkeys. Remove one first.",
    )
}

pub async fn add(
    app: &App,
    client: &Client,
    asked: Option<Token>,
    user: UserId,
    session: SessionId,
    name: &str,
    answer: &RegisterPublicKeyCredential,
) -> Result<(), Error> {
    let mut form = Form::default();
    let Some(name) = form.read("name", fields::name(name)) else {
        return Err(form.refuse());
    };
    let state: PasskeyRegistration =
        store::take(&app.database, asked, Purpose::Add, Some(session)).await?;
    let passkey = possible(app)?
        .finish_passkey_registration(answer, &state)
        .map_err(|error| {
            tracing::info!(%error, "A new passkey was refused");
            Error::PasskeyRefused
        })?;
    let mut db = app.database.begin().await?;
    if !store::add(&mut db, user, &name, &passkey).await? {
        return Err(Error::Conflict(
            "already_exists",
            "This passkey is in use already, or you have 10.",
        ));
    }
    let (change, action) = (AccessChange::PasskeyAdded, Action::PasskeyAdded);
    changed(&mut db, client, user, change, action).await?;
    db.commit().await?;
    Ok(())
}

pub async fn remove(
    app: &App,
    client: &Client,
    user: UserId,
    passkey: PasskeyId,
) -> Result<(), Error> {
    let mut db = app.database.begin().await?;
    if !store::remove(&mut db, user, passkey).await? {
        return Err(Error::NotFound);
    }
    let (change, action) = (AccessChange::PasskeyRemoved, Action::PasskeyRemoved);
    changed(&mut db, client, user, change, action).await?;
    db.commit().await?;
    Ok(())
}

/// Every new or lost way into an account is in its activity and in an email to its owner.
pub async fn changed(
    db: &mut sqlx::PgConnection,
    client: &Client,
    user: UserId,
    change: AccessChange,
    action: Action,
) -> Result<(), Error> {
    let mail = Mail::Access {
        user,
        change,
        device: client.device.clone(),
    };
    outbox::add(db, mail).await?;
    audit::record(db, client, action, Some(user), Some(user)).await
}
