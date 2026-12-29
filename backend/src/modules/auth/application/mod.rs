//! What a person can do. No HTTP in here, and no SQL.

pub mod accounts;
pub mod connected;
pub mod devices;
pub mod email;
pub mod passkeys;
pub mod password;
pub mod sign_in;
pub mod two_step;

use zeroize::Zeroizing;

use secrecy::{ExposeSecret, SecretString};
use uuid::Uuid;

use super::{
    domain::{fields::Email, ids::UserId, password as rules, token::Token},
    infrastructure::{accounts as store, hasher::StoredHash},
};
use crate::{App, error::Error, keyed};

/// The rules for every new password. `about` holds the name and the email of its owner.
pub async fn new_password(
    app: &App,
    site: &str,
    password: &SecretString,
    about: &[&str],
) -> Result<Zeroizing<String>, &'static str> {
    let password = rules::normalize(password);
    let host = app.settings.public_url.host_str().unwrap_or_default();
    rules::check(&password, &[about, &[site, host]].concat())?;
    if app.leaks.is_leaked(&password).await {
        return Err("leaked");
    }
    Ok(password)
}

/// For someone who is signed in and must prove it again.
async fn check_password(app: &App, user: UserId, password: &SecretString) -> Result<(), Error> {
    let stored = store::password(&app.database, user).await?;
    is_right(app, user.0, &stored, password)
        .await?
        .then_some(())
        .ok_or(Error::SignInFailed)
}

async fn is_right(
    app: &App,
    owner: Uuid,
    stored: &StoredHash,
    password: &SecretString,
) -> Result<bool, Error> {
    Ok(app
        .hasher
        .verify(rules::normalize(password), Some((owner, stored)))
        .await?
        .right)
}

fn email_hash(app: &App, email: &Email) -> [u8; 32] {
    keyed::hash(
        &app.settings.signing_key,
        "sign-in failures",
        email.normalized.as_bytes(),
    )
}

pub fn link_token(text: &SecretString) -> Result<Token, Error> {
    Token::parse(text.expose_secret()).ok_or(Error::LinkInvalid)
}
