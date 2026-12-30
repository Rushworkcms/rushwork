use std::collections::BTreeSet;

use axum::{Json, extract::State, http::StatusCode};

use super::{
    dto::{NewProgram, Program, Programs, SaveProgram},
    store::{self, START, Values},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::DAY,
    modules::{
        api_keys::secret::Code,
        audit::Action,
        auth::domain::fields,
        content::handlers::sentence,
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::AppId,
            permission::Permission,
        },
        websites::dto::EnvironmentKind,
    },
};

/// The apps of a project, without their tokens.
///
/// Needs `apps.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/apps", tag = "Apps", params(("project" = String, Path)), responses(
    (status = 200, body = Programs),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(access: ProjectAccess) -> Result<Json<Programs>, Error> {
    access.may(Permission::AppsManage).await?;
    let mut db = access.db().await?;
    let mine = access.permissions().iter().copied();
    Ok(Json(Programs {
        apps: store::list(&mut db, None).await?,
        may_have: mine.filter(|one| one.fits_an_app()).collect(),
    }))
}

async fn one(db: &mut ProjectDb, id: AppId) -> Result<Program, Error> {
    let found = store::list(db, Some(id)).await?.into_iter().next();
    found.ok_or(Error::NotFound)
}

/// Nobody can give an app more than they have. Otherwise its token would be a way around their role.
fn check(
    access: &ProjectAccess,
    input: &SaveProgram,
    environments: &BTreeSet<EnvironmentKind>,
) -> Result<(String, String, Vec<&'static str>), Error> {
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let description = form.read("description", sentence(&input.description));
    let fine = if input.permissions.is_empty() {
        Err("required")
    } else if !input.permissions.iter().all(|one| one.fits_an_app()) {
        Err("not_for_apps")
    } else {
        Ok(())
    };
    let fine = form.read("permissions", fine);
    let publishes = input.permissions.contains(&Permission::ContentPublish);
    let somewhere = if publishes && environments.is_empty() {
        Err("required")
    } else {
        Ok(())
    };
    let somewhere = form.read("environments", somewhere);
    let (Some(name), Some(description), Some(()), Some(())) = (name, description, fine, somewhere)
    else {
        return Err(form.refuse());
    };
    has_them(access, &input.permissions, environments)?;
    let words = input.permissions.iter().map(|one| one.name()).collect();
    Ok((name, description, words))
}

fn has_them(
    access: &ProjectAccess,
    wanted: &BTreeSet<Permission>,
    environments: &BTreeSet<EnvironmentKind>,
) -> Result<(), Error> {
    let live = wanted.contains(&Permission::ContentPublish)
        && environments.contains(&EnvironmentKind::Production);
    let has = access.has_all(wanted) && (!live || access.has(Permission::ContentPublishProduction));
    has.then_some(()).ok_or(Error::Conflict(
        "more_than_you",
        "This app can do more than your role allows, so someone with those permissions must do it.",
    ))
}

async fn save_environments(
    db: &mut ProjectDb,
    id: AppId,
    environments: &BTreeSet<EnvironmentKind>,
) -> Result<(), Error> {
    if store::set_environments(db, id, environments).await? {
        return Ok(());
    }
    Err(Error::InvalidFields(vec![("environments", "unknown")]))
}

/// Add an app. The answer shows its token once.
///
/// Needs `apps.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/apps", tag = "Apps", params(("project" = String, Path)), request_body = SaveProgram, responses(
    (status = 201, body = NewProgram),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`more_than_you`, `too_many` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn add(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<SaveProgram>,
) -> Result<(StatusCode, Json<NewProgram>), Error> {
    access.may_change(Permission::AppsManage).await?;
    let development = || BTreeSet::from([EnvironmentKind::Development]);
    let environments = input.environments.clone().unwrap_or_else(development);
    let (name, description, permissions) = check(&access, &input, &environments)?;
    // A token outlives the session that made it, so a session left open is not enough.
    access.person.checked()?;
    app.limit("app-token", &access.project.id.0.to_string(), 20, DAY)
        .await?;
    let token = Code::random(START)?;
    let mut db = access.db_to_count().await?;
    let values = Values {
        name: &name,
        description: &description,
        permissions,
    };
    let id = store::add(&mut db, values, &token, access.user()).await?;
    let id = id.ok_or(Error::Conflict(
        "too_many",
        "A project can have at most 50 apps.",
    ))?;
    save_environments(&mut db, id, &environments).await?;
    access
        .record(&mut db, Action::AppAdded, ("app", id.0))
        .await?;
    let app = one(&mut db, id).await?;
    db.commit().await?;
    let token = token.text();
    Ok((StatusCode::CREATED, Json(NewProgram { app, token })))
}

/// Change the name and what the app may do. It counts from its next request on.
///
/// Needs `apps.manage`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/apps/{app_id}", tag = "Apps", params(("project" = String, Path), ("app_id" = AppId, Path)), request_body = SaveProgram, responses(
    (status = 200, body = Program),
    (status = 403, body = ErrorBody, description = "`permission_denied` or `step_up_required`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`more_than_you` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change(
    access: ProjectAccess,
    Id(id): Id<AppId>,
    Json(input): Json<SaveProgram>,
) -> Result<Json<Program>, Error> {
    access.may_change(Permission::AppsManage).await?;
    let mut db = access.db_to_change().await?;
    let before = one(&mut db, id).await?;
    let environments = input.environments.as_ref().unwrap_or(&before.environments);
    let (name, description, permissions) = check(&access, &input, environments)?;
    if !before.permissions.is_superset(&input.permissions)
        || !before.environments.is_superset(environments)
    {
        access.person.checked()?;
    }
    let values = Values {
        name: &name,
        description: &description,
        permissions,
    };
    store::change(&mut db, id, values).await?;
    save_environments(&mut db, id, environments).await?;
    access
        .record(&mut db, Action::AppChanged, ("app", id.0))
        .await?;
    let app = one(&mut db, id).await?;
    db.commit().await?;
    Ok(Json(app))
}

/// Make a new token. The old one stops at once.
///
/// Needs `apps.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/apps/{app_id}/new-token", tag = "Apps", params(("project" = String, Path), ("app_id" = AppId, Path)), responses(
    (status = 200, body = NewProgram),
    (status = 403, body = ErrorBody, description = "`permission_denied` or `step_up_required`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`more_than_you` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn new_token(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<AppId>,
) -> Result<Json<NewProgram>, Error> {
    access.may_change(Permission::AppsManage).await?;
    let mut db = access.db_to_change().await?;
    let before = one(&mut db, id).await?;
    has_them(&access, &before.permissions, &before.environments)?;
    access.person.checked()?;
    app.limit("app-token", &access.project.id.0.to_string(), 20, DAY)
        .await?;
    let token = Code::random(START)?;
    store::renew(&mut db, id, &token, access.user()).await?;
    access
        .record(&mut db, Action::AppTokenRenewed, ("app", id.0))
        .await?;
    let app = one(&mut db, id).await?;
    db.commit().await?;
    let token = token.text();
    Ok(Json(NewProgram { app, token }))
}

/// Remove an app. Its token stops at once. What it wrote stays.
///
/// Needs `apps.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/apps/{app_id}", tag = "Apps", params(("project" = String, Path), ("app_id" = AppId, Path)), responses(
    (status = 204, description = "Removed"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn remove(access: ProjectAccess, Id(id): Id<AppId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::AppsManage).await?;
    let mut db = access.db_to_change().await?;
    if !store::remove(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    access
        .record(&mut db, Action::AppRemoved, ("app", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
