use axum::{
    extract::{Path, Query},
    http::{HeaderValue, header},
};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use super::*;
use crate::modules::auth::{
    application::connected::{self, Brought, Outcome, Problem},
    domain::{ids::ConnectedId, provider::Provider},
    dto::{Leave, PageToOpen},
};

const TRIP_SECONDS: i64 = 10 * 60;

/// Begin to sign in through a provider.
#[utoipa::path(post, path = "/api/v1/auth/providers/{provider}/start", tag = "Connected accounts",
    params(("provider" = Provider, Path)), request_body = Leave, responses(
    (status = 200, body = PageToOpen),
    (status = 404, body = ErrorBody, description = "This server does not use this provider"),
    (status = 429, body = ErrorBody, description = "`too_many`, counted for the network")
))]
pub async fn start_sign_in(
    State(app): State<App>,
    client: Client,
    Path(provider): Path<Provider>,
    Json(input): Json<Leave>,
) -> Result<(HeaderMap, Json<PageToOpen>), Error> {
    app.limit_network("provider-start", &client, 30, 5 * MINUTE)
        .await?;
    leave(&app, provider, None, &input.next).await
}

/// Begin to connect an account of a provider to yours.
#[utoipa::path(post, path = "/api/v1/account/connected-accounts/{provider}/start", tag = "Connected accounts",
    params(("provider" = Provider, Path)), responses(
    (status = 200, body = PageToOpen),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "This server does not use this provider"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start_connecting(
    State(app): State<App>,
    current: Current,
    Path(provider): Path<Provider>,
) -> Result<(HeaderMap, Json<PageToOpen>), Error> {
    current.checked()?;
    app.limit("connect", &current.user.0.to_string(), 20, HOUR)
        .await?;
    leave(&app, provider, Some(current.session), "/").await
}

async fn leave(
    app: &App,
    provider: Provider,
    session: Option<SessionId>,
    next: &str,
) -> Result<(HeaderMap, Json<PageToOpen>), Error> {
    let (address, token) = connected::leave(app, provider, session, next).await?;
    let mut answer = HeaderMap::new();
    cookies::set(&mut answer, cookies::PROVIDER, &token, TRIP_SECONDS)?;
    let address = address.into();
    Ok((answer, Json(PageToOpen { address })))
}

/// Providers add more to the address, so unknown names are no error here.
#[derive(Deserialize, IntoParams)]
pub struct FromProvider {
    code: Option<String>,
    state: Option<String>,
}

/// The provider sends the browser here. The answer is always a page of the Studio.
#[utoipa::path(get, path = "/api/v1/auth/providers/{provider}/callback", tag = "Connected accounts",
    params(("provider" = Provider, Path), FromProvider), responses(
    (status = 303, description = "To the page after the sign-in, or to the sign-in page with the problem")
))]
pub async fn come_back(
    State(app): State<App>,
    client: Client,
    headers: HeaderMap,
    Path(provider): Path<Provider>,
    Query(brought): Query<FromProvider>,
) -> Result<(StatusCode, HeaderMap), Error> {
    app.limit_network("login", &client, 30, 5 * MINUTE).await?;
    let token = cookies::read(&headers, cookies::PROVIDER);
    let brought = Brought {
        code: brought.code,
        state: brought.state,
    };
    let back =
        connected::come_back(&app, &client, provider, token, before(&headers), brought).await?;

    let mut answer = HeaderMap::new();
    let mut page = app.settings.public_url.clone();
    page.set_path(if back.connecting {
        "/account/security"
    } else {
        "/sign-in"
    });
    let mut say = |name: &str, value: &str| {
        page.query_pairs_mut().append_pair(name, value);
    };
    match &back.outcome {
        Outcome::In(Answer::SignedIn(signed_in)) => answer = welcome_cookies(&app, signed_in)?,
        Outcome::In(Answer::CodeNeeded(challenge)) => {
            let seconds = CHALLENGE_SECONDS;
            cookies::set(&mut answer, cookies::CHALLENGE, challenge, seconds)?;
            say("step", "code");
        }
        Outcome::Connected => say("connected", provider.key()),
        Outcome::Problem(problem) => {
            say("problem", Problem::key(*problem));
            say("provider", provider.key());
        }
    }
    if back.next != "/" {
        say("next", &back.next);
    }
    cookies::clear(&mut answer, cookies::PROVIDER)?;
    let page = HeaderValue::from_str(page.as_str()).map_err(|_| Error::Internal)?;
    answer.insert(header::LOCATION, page);
    Ok((StatusCode::SEE_OTHER, answer))
}

/// Disconnect an account. It no longer signs you in, and you get an email about it.
#[utoipa::path(delete, path = "/api/v1/account/connected-accounts/{connected_id}", tag = "Connected accounts",
    params(("connected_id" = Uuid, Path)), responses(
    (status = 204, description = "Disconnected"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Not one of yours")
))]
pub async fn remove(
    State(app): State<App>,
    client: Client,
    current: Current,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, Error> {
    current.checked()?;
    connected::remove(&app, &client, current.user, ConnectedId(id)).await?;
    Ok(StatusCode::NO_CONTENT)
}
