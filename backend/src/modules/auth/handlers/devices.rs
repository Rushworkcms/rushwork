use axum::extract::{Path, Query};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use super::*;
use crate::modules::{
    audit::{self, Activity},
    auth::{
        application::{devices, two_step as two_step_rules},
        dto::{Device, Security},
        infrastructure::{connected, passkeys, two_step},
    },
};

const EVENTS_PER_PAGE: usize = 50;

/// Where the account is signed in.
#[utoipa::path(get, path = "/api/v1/auth/sessions", tag = "Devices", responses(
    (status = 200, body = [Device], description = "This one first"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn devices(State(app): State<App>, current: Current) -> Result<Json<Vec<Device>>, Error> {
    let devices = sessions::list(&app.database, current.user, current.session).await?;
    Ok(Json(devices))
}

/// Sign out one device.
#[utoipa::path(delete, path = "/api/v1/auth/sessions/{session_id}", tag = "Devices",
    params(("session_id" = Uuid, Path)), responses(
    (status = 204, description = "Signed out"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`"),
    (status = 404, body = ErrorBody, description = "Not one of yours, or signed out already")
))]
pub async fn sign_out_device(
    State(app): State<App>,
    client: Client,
    current: Current,
    Path(session): Path<Uuid>,
) -> Result<StatusCode, Error> {
    let session = SessionId(session);
    devices::sign_out_one(&app, &client, current.user, current.session, session).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Sign out everywhere except here.
#[utoipa::path(post, path = "/api/v1/auth/sessions/revoke-all", tag = "Devices", responses(
    (status = 204, description = "Signed out. This device stays"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn sign_out_other_devices(
    State(app): State<App>,
    client: Client,
    current: Current,
) -> Result<StatusCode, Error> {
    devices::sign_out_others(&app, &client, current.user, current.session).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// How your account is protected.
#[utoipa::path(get, path = "/api/v1/account/security", tag = "Account", responses(
    (status = 200, body = Security),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn security(State(app): State<App>, current: Current) -> Result<Json<Security>, Error> {
    let (database, user) = (&app.database, current.user);
    let devices = sessions::list(database, user, current.session).await?;
    let mut two_step = two_step::describe(database, user).await?;
    two_step.required = two_step_rules::is_required(&app, user).await?;
    Ok(Json(Security {
        two_step,
        passkeys: passkeys::list(database, user).await?,
        passkeys_possible: app.passkeys.is_some(),
        connected_accounts: connected::list(database, user).await?,
        providers: app.providers.list.iter().map(|one| one.provider).collect(),
        devices: i64::try_from(devices.len()).map_err(|_| Error::Internal)?,
        refused_at: audit::last_refused(database, user).await?,
        checked: current.fresh,
    }))
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// The ID of the last event you have.
    before: Option<Uuid>,
}

/// What happened to your account, newest first, 50 at a time.
#[utoipa::path(get, path = "/api/v1/account/activity", tag = "Account", params(Page), responses(
    (status = 200, body = Activity),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn activity(
    State(app): State<App>,
    current: Current,
    Query(page): Query<Page>,
) -> Result<Json<Activity>, Error> {
    let events = audit::about(&app.database, current.user, page.before, EVENTS_PER_PAGE).await?;
    Ok(Json(events))
}
