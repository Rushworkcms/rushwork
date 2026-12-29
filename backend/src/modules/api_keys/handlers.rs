use axum::{Json, extract::State, http::StatusCode};
use time::{Duration, OffsetDateTime};

use super::{
    dto::{CreateKey, Key as KeyDetails, Keys, Kind, NewKey, ReplaceKey},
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
/// Needs `keys.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/keys", tag = "API keys", params(("project" = String, Path)), request_body = CreateKey, responses(
    (status = 201, body = NewKey),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn create(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<CreateKey>,
) -> Result<(StatusCode, Json<NewKey>), Error> {
    access.may_change(Permission::KeysManage).await?;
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
    let (Some(name), Some(drafts)) = (name, drafts) else {
        return Err(form.refuse());
    };
    // A key outlives the session that made it, so a session left open is not enough.
    access.person.checked()?;
    app.limit("key", &access.project.id.0.to_string(), 20, DAY)
        .await?;
    let mut db = access.db().await?;
    let environment = open_environment(&mut db, input.environment).await?;
    let key = Key::random(input.kind)?;
    let new = New {
        name: &name,
        key: &key,
        environment,
        drafts,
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

/// Make a new key with the same reach. The old one works a little longer.
///
/// Needs `keys.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/keys/{key_id}/replace", tag = "API keys", params(("project" = String, Path), ("key_id" = KeyId, Path)), request_body = ReplaceKey, responses(
    (status = 201, body = NewKey),
    (status = 403, body = ErrorBody, description = "`permission_denied` or `step_up_required`"),
    (status = 404, body = ErrorBody, description = "Unknown, ended or revoked"),
    (status = 409, body = ErrorBody, description = "`environment_archived` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn replace(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<KeyId>,
    Json(input): Json<ReplaceKey>,
) -> Result<(StatusCode, Json<NewKey>), Error> {
    access.may_change(Permission::KeysManage).await?;
    access.person.checked()?;
    app.limit("key", &access.project.id.0.to_string(), 20, DAY)
        .await?;
    let mut db = access.db().await?;
    let old = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    open_environment(&mut db, old.environment).await?;
    let key = Key::random(old.kind)?;
    let new = New {
        name: &old.name,
        key: &key,
        environment: old.environment_id,
        drafts: old.drafts,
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
/// Needs `keys.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/keys/{key_id}/revoke", tag = "API keys", params(("project" = String, Path), ("key_id" = KeyId, Path)), responses(
    (status = 204, description = "Revoked"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn revoke(access: ProjectAccess, Id(id): Id<KeyId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::KeysManage).await?;
    let mut db = access.db().await?;
    if !store::revoke(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    access
        .record(&mut db, Action::KeyRevoked, ("key", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
