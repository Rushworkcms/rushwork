use super::*;
use crate::modules::auth::{
    application::two_step::{self, Code},
    dto::{CheckAgain, CodeOnly, NewApp, RecoveryCodes},
};

async fn finish_sign_in(
    app: &App,
    client: &Client,
    headers: &HeaderMap,
    code: Code,
) -> Result<(HeaderMap, Json<Person>), Error> {
    app.limit_network("login-code", client, 30, 5 * MINUTE)
        .await?;
    let challenge = cookies::read(headers, cookies::CHALLENGE);
    let signed_in = two_step::finish_sign_in(app, client, challenge, before(headers), code).await?;
    let (mut answer, person) = welcome(app, signed_in)?;
    cookies::clear(&mut answer, cookies::CHALLENGE)?;
    Ok((answer, person))
}

/// Finish signing in with the 6 digits from the app.
#[utoipa::path(post, path = "/api/v1/auth/mfa/totp/verify", tag = "Two-step codes", request_body = CodeOnly, responses(
    (status = 200, body = Person),
    (status = 410, body = ErrorBody, description = "`attempt_over`: 5 tries or 5 minutes are over. Sign in again"),
    (status = 422, body = ErrorBody, description = "`code_invalid`"),
    (status = 429, body = ErrorBody, description = "`too_many`, counted for the network")
))]
pub async fn verify_code(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    Json(input): Json<CodeOnly>,
) -> Result<(HeaderMap, Json<Person>), Error> {
    finish_sign_in(&app, &client, &headers, Code::App(input.code)).await
}

/// Finish signing in with a recovery code. It shares the same 5 tries.
#[utoipa::path(post, path = "/api/v1/auth/mfa/recovery-codes/verify", tag = "Two-step codes", request_body = CodeOnly, responses(
    (status = 200, body = Person),
    (status = 410, body = ErrorBody, description = "`attempt_over`: 5 tries or 5 minutes are over. Sign in again"),
    (status = 422, body = ErrorBody, description = "`code_invalid`"),
    (status = 429, body = ErrorBody, description = "`too_many`, counted for the network")
))]
pub async fn verify_recovery_code(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    Json(input): Json<CodeOnly>,
) -> Result<(HeaderMap, Json<Person>), Error> {
    finish_sign_in(&app, &client, &headers, Code::Recovery(input.code)).await
}

/// Prove again that it is you. Sensitive changes need this when the last check is over 10 minutes old.
#[utoipa::path(post, path = "/api/v1/auth/step-up", tag = "Session", request_body = CheckAgain, responses(
    (status = 204, description = "Checked. The session cookie has a new value"),
    (status = 401, body = ErrorBody, description = "`sign_in_failed`: the password or the code is wrong"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check_again(
    State(app): State<App>,
    client: Client,
    AnySession(current): AnySession,
    Json(input): Json<CheckAgain>,
) -> Result<(StatusCode, HeaderMap), Error> {
    app.limit("check", &current.user.0.to_string(), 5, 10 * MINUTE)
        .await?;
    let version = current.security_version;
    let token =
        two_step::check_again(&app, &client, current.user, current.session, version, input).await?;
    let mut answer = HeaderMap::new();
    session_cookie(&app, &mut answer, &token)?;
    Ok((StatusCode::NO_CONTENT, answer))
}

/// Start to add an authenticator app, or to replace the one in use.
#[utoipa::path(post, path = "/api/v1/auth/mfa/totp/setup", tag = "Two-step codes", responses(
    (status = 200, body = NewApp),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn add_app(
    State(app): State<App>,
    AnySession(current): AnySession,
) -> Result<Json<NewApp>, Error> {
    current.checked()?;
    app.limit("add-app", &current.user.0.to_string(), 10, HOUR)
        .await?;
    Ok(Json(two_step::add_app(&app, current.user).await?))
}

/// Turn the new app on with its first code. Other devices are signed out.
#[utoipa::path(post, path = "/api/v1/auth/mfa/totp/confirm", tag = "Two-step codes", request_body = CodeOnly, responses(
    (status = 200, body = RecoveryCodes, description = "The session cookie has a new value"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 410, body = ErrorBody, description = "`attempt_over`: 5 tries or 30 minutes are over. Start again"),
    (status = 422, body = ErrorBody, description = "`code_invalid`")
))]
pub async fn confirm_app(
    State(app): State<App>,
    client: Client,
    AnySession(current): AnySession,
    Json(input): Json<CodeOnly>,
) -> Result<(HeaderMap, Json<RecoveryCodes>), Error> {
    let (token, codes) =
        two_step::confirm_app(&app, &client, current.user, current.session, &input.code).await?;
    let mut answer = HeaderMap::new();
    session_cookie(&app, &mut answer, &token)?;
    Ok((answer, Json(codes)))
}

/// Make 10 new recovery codes. The old ones stop working.
#[utoipa::path(post, path = "/api/v1/auth/mfa/recovery-codes/regenerate", tag = "Two-step codes", responses(
    (status = 200, body = RecoveryCodes),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Two-step codes are off"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn renew_recovery_codes(
    State(app): State<App>,
    client: Client,
    current: Current,
) -> Result<Json<RecoveryCodes>, Error> {
    current.checked()?;
    app.limit("recovery-codes", &current.user.0.to_string(), 3, DAY)
        .await?;
    Ok(Json(
        two_step::renew_recovery_codes(&app, &client, current.user).await?,
    ))
}

/// Turn two-step codes off. Other devices are signed out.
#[utoipa::path(post, path = "/api/v1/auth/mfa/disable", tag = "Two-step codes", responses(
    (status = 204, description = "Off. The session cookie has a new value"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "They were off already"),
    (status = 409, body = ErrorBody, description = "`required_by_role`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn turn_off(
    State(app): State<App>,
    client: Client,
    current: Current,
) -> Result<(StatusCode, HeaderMap), Error> {
    current.checked()?;
    app.limit("two-step-off", &current.user.0.to_string(), 3, DAY)
        .await?;
    let token = two_step::turn_off(&app, &client, current.user, current.session).await?;
    let mut answer = HeaderMap::new();
    session_cookie(&app, &mut answer, &token)?;
    Ok((StatusCode::NO_CONTENT, answer))
}
