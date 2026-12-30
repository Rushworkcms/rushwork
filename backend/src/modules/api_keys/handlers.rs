use axum::{Json, extract::State, http::StatusCode};
use ipnet::IpNet;
use time::{Duration, OffsetDateTime};

use super::{
    dto::{ChangeKey, CreateKey, Key as KeyDetails, Keys, Kind, NewKey, PER_MINUTE, ReplaceKey},
    networks,
    secret::Key,
    store::{self, New},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::DAY,
    modules::{
        audit::Action,
        auth::domain::fields,
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::KeyId,
            permission::Permission,
        },
        usage::{self, full::Full},
        websites::handlers::open_environment,
    },
    workers::outbox::{self, Task},
};

/// The keys that work, without the keys themselves.
///
/// Needs `keys.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/keys", tag = "API keys", params(("project" = String, Path)), responses(
    (status = 200, body = Keys),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(access: ProjectAccess) -> Result<Json<Keys>, Error> {
    access.may(Permission::KeysRead).await?;
    let mut db = access.db().await?;
    let keys = store::list(&mut db).await?;
    Ok(Json(Keys {
        keys: keys.into_iter().map(Into::into).collect(),
    }))
}

/// One key.
///
/// Needs `keys.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/keys/{key_id}", tag = "API keys", params(("project" = String, Path), ("key_id" = KeyId, Path)), responses(
    (status = 200, body = KeyDetails),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Unknown, ended or revoked")
))]
pub async fn read(access: ProjectAccess, Id(id): Id<KeyId>) -> Result<Json<KeyDetails>, Error> {
    access.may(Permission::KeysRead).await?;
    let mut db = access.db().await?;
    let key = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    Ok(Json(key.into()))
}

/// The owners hear about the end 14 days and one day before.
async fn plan_warnings(
    db: &mut ProjectDb,
    key: KeyId,
    ends_at: Option<OffsetDateTime>,
) -> Result<(), Error> {
    let Some(ends_at) = ends_at else {
        return Ok(());
    };
    let project = db.project;
    for days in [14, 1] {
        let at = ends_at - Duration::days(days);
        if at > OffsetDateTime::now_utc() {
            outbox::add_task(db, Task::WarnAboutKey { project, key }, Some(at)).await?;
        }
    }
    Ok(())
}

/// For a key that exists. It never moves to another environment, so this is asked before the change begins.
async fn may_manage(access: &ProjectAccess, id: KeyId) -> Result<(), Error> {
    access.may_change(Permission::KeysManage).await?;
    match store::read(&mut access.db().await?, id).await? {
        Some(key) => access.may_manage_keys(key.environment).await,
        // The change itself says that there is none.
        None => Ok(()),
    }
}

/// The number and the list of a form. Both are there when nothing is wrong. `most` is the limit of the project.
fn limits(
    form: &mut Form,
    kind: Kind,
    per_minute: i32,
    most: i32,
    list: &[String],
) -> Option<(i32, Vec<IpNet>)> {
    let fits = (1..=most).contains(&per_minute);
    let per_minute = form.read(
        "per_minute",
        fits.then_some(per_minute).ok_or("out_of_range"),
    );
    let list = form.read(
        "networks",
        if kind == Kind::Public && !list.is_empty() {
            Err("only_secret")
        } else {
            networks::read(list)
        },
    );
    per_minute.zip(list)
}

/// A key that works, for changing or replacing it.
async fn working(db: &mut ProjectDb, id: KeyId) -> Result<store::Row, Error> {
    match store::read(db, id).await? {
        Some(key) => Ok(key),
        None if store::existed(db, id).await? => Err(Error::Conflict(
            "key_ended",
            "This key no longer works. Create another one.",
        )),
        None => Err(Error::NotFound),
    }
}

async fn save(db: &mut ProjectDb, key: &Key, new: New<'_>) -> Result<(KeyId, Json<NewKey>), Error> {
    let id = store::add(db, new).await?;
    let row = store::read(db, id).await?.ok_or(Error::Internal)?;
    plan_warnings(db, id, row.ends_at).await?;
    let answer = NewKey {
        details: row.into(),
        key: key.text(),
    };
    Ok((id, Json(answer)))
}

/// Create a key. The answer shows it once.
///
/// Needs `keys.manage`, and for production also `keys.manage_production`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/keys", tag = "API keys", params(("project" = String, Path)), request_body = CreateKey, responses(
    (status = 201, body = NewKey),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`limit_reached`, `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn create(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<CreateKey>,
) -> Result<(StatusCode, Json<NewKey>), Error> {
    access.may_manage_keys(input.environment).await?;
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let drafts = form.read(
        "drafts",
        if input.drafts && input.kind == Kind::Public {
            Err("only_secret")
        } else {
            Ok(input.drafts)
        },
    );
    let server = &app.settings.limits;
    let most = usage::store::limits(&mut access.db().await?, server)
        .await?
        .per_minute;
    let per_minute = input.per_minute.unwrap_or(PER_MINUTE.min(most));
    let limits = limits(&mut form, input.kind, per_minute, most, &input.networks);
    let (Some(name), Some(drafts), Some((per_minute, networks))) = (name, drafts, limits) else {
        return Err(form.refuse());
    };
    // A key outlives the session that made it, so a session left open is not enough.
    access.person.checked()?;
    app.limit("key", &access.project.id.0.to_string(), 20, DAY)
        .await?;
    let mut db = access.db_to_count().await?;
    let environment = open_environment(&mut db, input.environment).await?;
    let most = usage::store::limits(&mut db, server).await?.keys;
    let used = store::count(&mut db).await?;
    if used >= most.into() {
        return Err(Error::LimitReached(Full::Keys(used, most)));
    }
    let key = Key::random(input.kind)?;
    let new = New {
        name: &name,
        key: &key,
        environment,
        drafts,
        per_minute,
        networks: &networks,
        by: access.user(),
        days: input.lifetime.days(),
        replaces: None,
    };
    let (id, answer) = save(&mut db, &key, new).await?;
    access
        .record(&mut db, Action::KeyCreated, ("key", id.0))
        .await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, answer))
}

/// Change how often a key may ask, and from where. It counts from the next request.
///
/// Needs `keys.manage`, and for production also `keys.manage_production`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/keys/{key_id}", tag = "API keys", params(("project" = String, Path), ("key_id" = KeyId, Path)), request_body = ChangeKey, responses(
    (status = 200, body = KeyDetails),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`key_ended`: it ended or was revoked. `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `per_minute` or `networks`")
))]
pub async fn change(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<KeyId>,
    Json(input): Json<ChangeKey>,
) -> Result<Json<KeyDetails>, Error> {
    may_manage(&access, id).await?;
    // A session left open could otherwise open a stolen key to every address.
    access.person.checked()?;
    let mut db = access.db_to_change().await?;
    let key = working(&mut db, id).await?;
    let mut form = Form::default();
    let most = usage::store::limits(&mut db, &app.settings.limits)
        .await?
        .per_minute;
    // A limit of the project that was lowered later never stands in the way of a safer list of networks.
    let most = most.max(key.per_minute);
    let limits = limits(&mut form, key.kind, input.per_minute, most, &input.networks);
    let Some((per_minute, networks)) = limits else {
        return Err(form.refuse());
    };
    store::change(&mut db, id, per_minute, &networks).await?;
    let key = store::read(&mut db, id).await?.ok_or(Error::Internal)?;
    access
        .record(&mut db, Action::KeyLimitsChanged, ("key", id.0))
        .await?;
    db.commit().await?;
    Ok(Json(key.into()))
}

/// Make a new key with the same reach and the same limits. The old one works a little longer.
/// This also works above the limit of keys, so nobody keeps a key that should go.
///
/// Needs `keys.manage`, and for production also `keys.manage_production`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/keys/{key_id}/replace", tag = "API keys", params(("project" = String, Path), ("key_id" = KeyId, Path)), request_body = ReplaceKey, responses(
    (status = 201, body = NewKey),
    (status = 403, body = ErrorBody, description = "`permission_denied` or `step_up_required`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`key_ended`: it ended or was revoked. `environment_archived` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn replace(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<KeyId>,
    Json(input): Json<ReplaceKey>,
) -> Result<(StatusCode, Json<NewKey>), Error> {
    may_manage(&access, id).await?;
    access.person.checked()?;
    app.limit("key", &access.project.id.0.to_string(), 20, DAY)
        .await?;
    let mut db = access.db_to_change().await?;
    let old = working(&mut db, id).await?;
    open_environment(&mut db, old.environment).await?;
    let key = Key::random(old.kind)?;
    let new = New {
        name: &old.name,
        key: &key,
        environment: old.environment_id,
        drafts: old.drafts,
        per_minute: old.per_minute,
        networks: &old.networks,
        by: access.user(),
        days: store::days(&mut db, id).await?,
        replaces: Some(id),
    };
    let (_, answer) = save(&mut db, &key, new).await?;
    store::end_in(&mut db, id, input.old_key_works.hours()).await?;
    access
        .record(&mut db, Action::KeyReplaced, ("key", id.0))
        .await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, answer))
}

/// Stop a key for good, with its next request.
///
/// Needs `keys.manage`, and for production also `keys.manage_production`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/keys/{key_id}/revoke", tag = "API keys", params(("project" = String, Path), ("key_id" = KeyId, Path)), responses(
    (status = 204, description = "Revoked"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn revoke(access: ProjectAccess, Id(id): Id<KeyId>) -> Result<StatusCode, Error> {
    may_manage(&access, id).await?;
    let mut db = access.db_to_change().await?;
    if !store::revoke(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    access
        .record(&mut db, Action::KeyRevoked, ("key", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
