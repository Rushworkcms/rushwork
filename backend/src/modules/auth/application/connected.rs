//! Signing in through Google, Microsoft or GitHub. It takes the place of the password only:
//! two-step codes are still asked. An account there opens one here only after its owner connected the two.

use url::Url;

use super::{
    passkeys::changed,
    sign_in::{self, Answer, Before},
};
use crate::{
    App,
    error::Error,
    keyed,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::{
            domain::{
                ids::{ConnectedId, SessionId, UserId},
                provider::Provider,
                token::Token,
            },
            infrastructure::{
                connected as store,
                providers::{Connection, Identity, Trip},
                sessions, two_step,
            },
        },
    },
    workers::outbox::AccessChange,
};

/// Everything about one trip comes from the token in the cookie of this browser.
/// A state or a code from another browser therefore fits nothing here.
struct Secrets {
    back: String,
    state: String,
    nonce: String,
    verifier: String,
}

impl Secrets {
    fn new(app: &App, provider: Provider, token: &Token) -> Result<Self, Error> {
        let make = |purpose| {
            let key = &app.settings.signing_key;
            Token::from_bytes(keyed::hash(key, purpose, token.bytes())).text()
        };
        // Each provider has an address of its own, so an answer of one never counts as one of another.
        let back = format!("api/v1/auth/providers/{}/callback", provider.key());
        let back = app.settings.public_url.join(&back);
        Ok(Self {
            back: back.map_err(|_| Error::Internal)?.into(),
            state: make("provider state"),
            nonce: make("provider nonce"),
            verifier: make("provider verifier"),
        })
    }

    fn trip(&self) -> Trip<'_> {
        Trip {
            back: &self.back,
            state: &self.state,
            nonce: &self.nonce,
            verifier: &self.verifier,
        }
    }
}

fn connection(app: &App, provider: Provider) -> Result<&Connection, Error> {
    app.providers.find(provider).ok_or(Error::NotFound)
}

/// `session` when somebody signed in connects an account. The answer is the page to open, and the cookie.
pub async fn leave(
    app: &App,
    provider: Provider,
    session: Option<SessionId>,
    next: &str,
) -> Result<(Url, Token), Error> {
    let connection = connection(app, provider)?;
    // The Studio checks it again before it goes there.
    let next = if next.starts_with('/') && next.len() <= 300 {
        next
    } else {
        "/"
    };
    let token = store::leave(&app.database, provider, session, next).await?;
    let secrets = Secrets::new(app, provider, &token)?;
    Ok((connection.address(&secrets.trip()), token))
}

/// What the browser brings back.
pub struct Brought {
    pub code: Option<String>,
    pub state: Option<String>,
}

pub enum Outcome {
    /// Signed in, or only the code is missing.
    In(Answer),
    Connected,
    Problem(Problem),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The trip took too long, was used before, or began in another browser.
    Over,
    Cancelled,
    /// The provider did not answer, or its answer was not right.
    Refused,
    /// Nobody connected this account.
    NotConnected,
    /// It is connected already, or another one of the same provider is.
    Taken,
}

impl Problem {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Over => "over",
            Self::Cancelled => "cancelled",
            Self::Refused => "refused",
            Self::NotConnected => "not_connected",
            Self::Taken => "taken",
        }
    }
}

pub struct Returned {
    pub outcome: Outcome,
    /// It was to connect an account, not to sign in.
    pub connecting: bool,
    pub next: String,
}

pub async fn come_back(
    app: &App,
    client: &Client,
    provider: Provider,
    token: Option<Token>,
    before: Before,
    brought: Brought,
) -> Result<Returned, Error> {
    let over = Returned {
        outcome: Outcome::Problem(Problem::Over),
        connecting: false,
        next: "/".into(),
    };
    let Some(token) = token else {
        return Ok(over);
    };
    let Some(left) = store::come_back(&app.database, provider, &token).await? else {
        return Ok(over);
    };
    let secrets = Secrets::new(app, provider, &token)?;
    // Two values that only this browser and the provider know, so it is no problem how fast they differ.
    let outcome = if brought.state.as_deref() != Some(&secrets.state) {
        Outcome::Problem(Problem::Over)
    } else if let Some(code) = &brought.code {
        let at = connection(app, provider)?;
        match app.providers.who(at, code, &secrets.trip()).await {
            None => Outcome::Problem(Problem::Refused),
            Some(who) => match left.session_id {
                Some(session) => connect(app, client, provider, &who, session, &before).await?,
                None => enter(app, client, &who, before).await?,
            },
        }
    } else {
        Outcome::Problem(Problem::Cancelled)
    };
    Ok(Returned {
        outcome,
        connecting: left.session_id.is_some(),
        next: left.next,
    })
}

async fn enter(
    app: &App,
    client: &Client,
    who: &Identity,
    before: Before,
) -> Result<Outcome, Error> {
    let found = store::find(&app.database, who).await?;
    let account = found.as_ref().map(|found| found.user_id);
    let Some(found) = found.filter(|found| found.active) else {
        let mut db = app.database.acquire().await?;
        audit::record(&mut db, client, Action::SignInRefused, None, account).await?;
        // A suspended account looks the same.
        return Ok(Outcome::Problem(Problem::NotConnected));
    };
    let (user, version) = (found.user_id, found.security_version);
    let device = sessions::known_device(&app.database, user, before.device.as_ref()).await?;
    let code_needed = two_step::is_on(&app.database, user).await?;

    let mut db = app.database.begin().await?;
    if !store::used(&mut db, found.id).await? {
        return Ok(Outcome::Problem(Problem::NotConnected));
    }
    if code_needed {
        let challenge = two_step::challenge(&mut db, user, version, device).await?;
        db.commit().await?;
        return Ok(Outcome::In(Answer::CodeNeeded(challenge)));
    }
    if let Some(old) = &before.session {
        sessions::end(&mut db, old).await?;
    }
    let signed_in = sign_in::open(app, &mut db, client, user, version, device, true).await?;
    let action = Action::SignedInWithConnectedAccount;
    audit::record(&mut db, client, action, Some(user), Some(user)).await?;
    db.commit().await?;
    Ok(Outcome::In(Answer::SignedIn(Box::new(signed_in))))
}

/// Only for the session that asked for it, and only while that one is still open.
async fn connect(
    app: &App,
    client: &Client,
    provider: Provider,
    who: &Identity,
    session: SessionId,
    before: &Before,
) -> Result<Outcome, Error> {
    let live = match &before.session {
        Some(token) => {
            sessions::find(&app.database, token, app.settings.two_step_for_everyone).await?
        }
        None => None,
    };
    let Some(live) = live.filter(|live| live.id == session && !live.limited) else {
        return Ok(Outcome::Problem(Problem::Over));
    };
    let mut db = app.database.begin().await?;
    if !store::add(&mut db, live.user_id, provider, who).await? {
        return Ok(Outcome::Problem(Problem::Taken));
    }
    let change = AccessChange::Connected { provider };
    changed(
        &mut db,
        client,
        live.user_id,
        change,
        Action::AccountConnected,
    )
    .await?;
    db.commit().await?;
    Ok(Outcome::Connected)
}

pub async fn remove(
    app: &App,
    client: &Client,
    user: UserId,
    id: ConnectedId,
) -> Result<(), Error> {
    let mut db = app.database.begin().await?;
    let provider = store::remove(&mut db, user, id)
        .await?
        .ok_or(Error::NotFound)?;
    let change = AccessChange::Disconnected { provider };
    changed(&mut db, client, user, change, Action::AccountDisconnected).await?;
    db.commit().await?;
    Ok(())
}
