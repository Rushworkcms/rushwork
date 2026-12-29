use axum::extract::Path;
use uuid::Uuid;

use super::*;
use crate::modules::auth::{
    application::passkeys,
    domain::{ids::PasskeyId, token::Token},
    dto::{AddPasskey, PasskeyQuestion, UsePasskey},
};

fn question(
    options: impl serde::Serialize,
    token: &Token,
) -> Result<(HeaderMap, Json<PasskeyQuestion>), Error> {
    let mut answer = HeaderMap::new();
    cookies::set(&mut answer, cookies::PASSKEY, token, CHALLENGE_SECONDS)?;
    let options = serde_json::to_value(options).map_err(|_| Error::Internal)?;
    Ok((answer, Json(PasskeyQuestion { options })))
}

/// Begin to sign in with a passkey.
#[utoipa::path(post, path = "/api/v1/auth/passkeys/sign-in/start", tag = "Passkeys", responses(
    (status = 200, body = PasskeyQuestion, description = "For `navigator.credentials.get`. Answer within 5 minutes"),
    (status = 404, body = ErrorBody, description = "This address has no name, so browsers offer no passkeys"),
    (status = 429, body = ErrorBody, description = "`too_many`, counted for the network")
))]
pub async fn start_sign_in(
    State(app): State<App>,
    client: Client,
) -> Result<(HeaderMap, Json<PasskeyQuestion>), Error> {
    app.limit_network("passkey-start", &client, 30, 5 * MINUTE)
        .await?;
    let (options, token) = passkeys::ask(&app, None).await?;
    question(options.public_key, &token)
}

/// Sign in with a passkey. No password and no code is needed.
#[utoipa::path(post, path = "/api/v1/auth/passkeys/sign-in", tag = "Passkeys", request_body = UsePasskey, responses(
    (status = 200, body = Person),
    (status = 401, body = ErrorBody, description = "`passkey_refused`, for every reason alike"),
    (status = 410, body = ErrorBody, description = "`attempt_over`: 5 minutes are over, or this was answered already"),
    (status = 429, body = ErrorBody, description = "`too_many`, counted for the network")
))]
pub async fn sign_in(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    Json(input): Json<UsePasskey>,
) -> Result<(HeaderMap, Json<Person>), Error> {
    app.limit_network("login", &client, 30, 5 * MINUTE).await?;
    let asked = cookies::read(&headers, cookies::PASSKEY);
    let signed_in =
        passkeys::sign_in(&app, &client, asked, before(&headers), &input.credential).await?;
    let (mut answer, person) = welcome(&app, signed_in)?;
    cookies::clear(&mut answer, cookies::PASSKEY)?;
    Ok((answer, person))
}

/// Begin to prove again that it is you, with a passkey.
#[utoipa::path(post, path = "/api/v1/auth/passkeys/step-up/start", tag = "Passkeys", responses(
    (status = 200, body = PasskeyQuestion, description = "For `navigator.credentials.get`. Answer within 5 minutes"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start_check(
    State(app): State<App>,
    AnySession(current): AnySession,
) -> Result<(HeaderMap, Json<PasskeyQuestion>), Error> {
    app.limit(
        "passkey-check",
        &current.user.0.to_string(),
        10,
        10 * MINUTE,
    )
    .await?;
    let (options, token) = passkeys::ask(&app, Some((current.session, current.user))).await?;
    question(options.public_key, &token)
}

/// Prove again that it is you, with a passkey instead of the password and the code.
#[utoipa::path(post, path = "/api/v1/auth/passkeys/step-up", tag = "Passkeys", request_body = UsePasskey, responses(
    (status = 204, description = "Checked. The session cookie has a new value"),
    (status = 401, body = ErrorBody, description = "`passkey_refused`"),
    (status = 410, body = ErrorBody, description = "`attempt_over`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    AnySession(current): AnySession,
    Json(input): Json<UsePasskey>,
) -> Result<(StatusCode, HeaderMap), Error> {
    app.limit("check", &current.user.0.to_string(), 5, 10 * MINUTE)
        .await?;
    let token = passkeys::check_again(
        &app,
        &client,
        cookies::read(&headers, cookies::PASSKEY),
        current.user,
        current.session,
        current.security_version,
        &input.credential,
    )
    .await?;
    let mut answer = HeaderMap::new();
    session_cookie(&app, &mut answer, &token)?;
    cookies::clear(&mut answer, cookies::PASSKEY)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Begin to add a passkey.
#[utoipa::path(post, path = "/api/v1/account/passkeys/start", tag = "Passkeys", responses(
    (status = 200, body = PasskeyQuestion, description = "For `navigator.credentials.create`. Answer within 5 minutes"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 409, body = ErrorBody, description = "`too_many`: there are 10"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start_adding(
    State(app): State<App>,
    current: Current,
) -> Result<(HeaderMap, Json<PasskeyQuestion>), Error> {
    current.checked()?;
    app.limit("passkey-add", &current.user.0.to_string(), 20, HOUR)
        .await?;
    let (options, token) = passkeys::prepare(&app, current.user, current.session).await?;
    question(options.public_key, &token)
}

/// Add a passkey. You get an email about it.
#[utoipa::path(post, path = "/api/v1/account/passkeys", tag = "Passkeys", request_body = AddPasskey, responses(
    (status = 204, description = "Added"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`, or `passkey_refused`"),
    (status = 409, body = ErrorBody, description = "`already_exists`"),
    (status = 410, body = ErrorBody, description = "`attempt_over`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. The question still counts")
))]
pub async fn add(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    current: Current,
    Json(input): Json<AddPasskey>,
) -> Result<(StatusCode, HeaderMap), Error> {
    passkeys::add(
        &app,
        &client,
        cookies::read(&headers, cookies::PASSKEY),
        current.user,
        current.session,
        &input.name,
        &input.credential,
    )
    .await?;
    let mut answer = HeaderMap::new();
    cookies::clear(&mut answer, cookies::PASSKEY)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Remove a passkey. It stops at once, and you get an email about it.
#[utoipa::path(delete, path = "/api/v1/account/passkeys/{passkey_id}", tag = "Passkeys",
    params(("passkey_id" = Uuid, Path)), responses(
    (status = 204, description = "Removed"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Not one of yours")
))]
pub async fn remove(
    State(app): State<App>,
    client: Client,
    current: Current,
    Path(passkey): Path<Uuid>,
) -> Result<StatusCode, Error> {
    current.checked()?;
    passkeys::remove(&app, &client, current.user, PasskeyId(passkey)).await?;
    Ok(StatusCode::NO_CONTENT)
}
