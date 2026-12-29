//! A write must come from our own page: right `Origin`, right token in a header, JSON body.
//! Sign-in is checked too. Otherwise another site could sign a person in to the attacker's account.

use axum::{
    extract::{Request, State},
    http::{HeaderMap, Method, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

use super::cookies;
use crate::{App, error::Error, keyed, modules::auth::domain::token::Token};

const HEADER: &str = "x-csrf-token";

pub async fn guard(State(app): State<App>, mut request: Request, next: Next) -> Response {
    // No browser adds this header by itself, so another site cannot send it. The cookies are dropped,
    // so such a request can only ever be what its token is.
    if bearer(request.headers()).is_some() {
        if !request.uri().path().starts_with("/projects/") {
            return Error::NotSignedIn.into_response();
        }
        request.headers_mut().remove(header::COOKIE);
        return next.run(request).await;
    }
    let reads = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    if !reads && !is_ours(&app, request.headers()) {
        return Error::CsrfFailed.into_response();
    }
    next.run(request).await
}

/// What follows `Bearer`. Another scheme can come from a proxy that asks for a password of its own.
pub fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::AUTHORIZATION)
        .iter()
        .find_map(|value| {
            let (scheme, text) = value.to_str().ok()?.split_once(' ')?;
            scheme.eq_ignore_ascii_case("bearer").then(|| text.trim())
        })
}

fn is_ours(app: &App, headers: &HeaderMap) -> bool {
    let text = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());
    let origin = app.settings.public_url.origin().ascii_serialization();
    let same_origin = text(header::ORIGIN.as_str()) == Some(origin.as_str())
        && matches!(text("sec-fetch-site"), None | Some("same-origin"));
    let (Some(owner), Some(token)) = (owner(headers), text(HEADER).and_then(Token::parse)) else {
        return false;
    };
    let (purpose, cookie) = owner;
    same_origin
        && keyed::matches(
            &app.settings.signing_key,
            purpose,
            &cookie.hash(),
            token.bytes(),
        )
}

/// The token belongs to one session, or to one visitor. A new session therefore needs a new token.
fn owner(headers: &HeaderMap) -> Option<(&'static str, Token)> {
    let session = cookies::read(headers, cookies::SESSION).map(|cookie| ("csrf session", cookie));
    session
        .or_else(|| cookies::read(headers, cookies::VISITOR).map(|cookie| ("csrf visitor", cookie)))
}

/// The token for this browser. The second value is a new visitor cookie, when it had none.
pub fn issue(app: &App, headers: &HeaderMap) -> Result<(Token, Option<Token>), Error> {
    let make = |purpose, cookie: &Token| {
        Token::from_bytes(keyed::hash(
            &app.settings.signing_key,
            purpose,
            &cookie.hash(),
        ))
    };
    if let Some((purpose, cookie)) = owner(headers) {
        return Ok((make(purpose, &cookie), None));
    }
    let visitor = Token::random()?;
    Ok((make("csrf visitor", &visitor), Some(visitor)))
}
