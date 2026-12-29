//! `__Host-` makes the browser refuse these cookies without HTTPS, from another host or for one path only.

use axum::http::{HeaderMap, HeaderValue, header};

use crate::{error::Error, modules::auth::domain::token::Token};

pub const SESSION: &str = "__Host-cms_session";
pub const DEVICE: &str = "__Host-cms_device";
/// The password was right and the code is missing. It opens nothing except the check of that code.
pub const CHALLENGE: &str = "__Host-cms_challenge";
/// The question that a passkey answers.
pub const PASSKEY: &str = "__Host-cms_passkey";
/// On the way to Google, Microsoft or GitHub and back.
pub const PROVIDER: &str = "__Host-cms_provider";
/// Only for people who are not signed in. It gives their CSRF token something to belong to.
pub const VISITOR: &str = "__Host-cms_visitor";

pub fn read(headers: &HeaderMap, name: &str) -> Option<Token> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(found, _)| *found == name)
        .and_then(|(_, value)| Token::parse(value))
}

pub fn set(headers: &mut HeaderMap, name: &str, token: &Token, seconds: i64) -> Result<(), Error> {
    append(
        headers,
        &format!("{name}={}; Max-Age={seconds}", token.text()),
    )
}

pub fn clear(headers: &mut HeaderMap, name: &str) -> Result<(), Error> {
    append(headers, &format!("{name}=; Max-Age=0"))
}

fn append(headers: &mut HeaderMap, start: &str) -> Result<(), Error> {
    let text = format!("{start}; Path=/; Secure; HttpOnly; SameSite=Lax");
    let mut value = HeaderValue::from_str(&text).map_err(|_| Error::Internal)?;
    value.set_sensitive(true);
    headers.append(header::SET_COOKIE, value);
    Ok(())
}
