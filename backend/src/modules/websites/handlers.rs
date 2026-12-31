use axum::{Json, extract::State, http::StatusCode};

use super::{
    dto::{
        AddWebsite, ChangeEnvironment, ChangeWebsite, Environment, EnvironmentKind, Environments,
        Website, WebsiteState, Websites,
    },
    host, store,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::{DAY, MINUTE},
    modules::{
        audit::Action,
        auth::domain::fields,
        content::{types, values},
        projects::{
            access::{Id, ProjectAccess},
            ids::{EnvironmentId, WebsiteId},
            permission::Permission,
        },
        usage::{self, full::Full},
    },
    workers::outbox::{self, Task},
};

async fn all_environments(access: &ProjectAccess) -> Result<Json<Environments>, Error> {
    Ok(Json(Environments {
        environments: some_environments(access, None).await?,
    }))
}

async fn some_environments(
    access: &ProjectAccess,
    id: Option<EnvironmentId>,
) -> Result<Vec<Environment>, Error> {
    let mut found = store::environments(&mut access.db().await?, id).await?;
    if !access.has(Permission::ContentRead) {
        for one in &mut found {
            (one.published, one.published_at) = (None, None);
        }
    }
    Ok(found)
}

/// The environments of a project.
///
/// Needs `project.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/environments", tag = "Environments", params(("project" = String, Path)), responses(
    (status = 200, body = Environments),
    (status = 404, body = ErrorBody)
))]
pub async fn environments(access: ProjectAccess) -> Result<Json<Environments>, Error> {
    access.may(Permission::ProjectRead).await?;
    all_environments(&access).await
}

/// One environment.
///
/// Needs `project.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/environments/{environment_id}", tag = "Environments", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path)), responses(
    (status = 200, body = Environment),
    (status = 404, body = ErrorBody)
))]
pub async fn environment(
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
) -> Result<Json<Environment>, Error> {
    access.may(Permission::ProjectRead).await?;
    let found = some_environments(&access, Some(id)).await?.pop();
    Ok(Json(found.ok_or(Error::NotFound)?))
}

/// Add staging. Production and development are always there.
///
/// Needs `environments.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/environments", tag = "Environments", params(("project" = String, Path)), responses(
    (status = 201, body = Environments),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`already_exists` or `project_archived`")
))]
pub async fn add_environment(
    access: ProjectAccess,
) -> Result<(StatusCode, Json<Environments>), Error> {
    access.may_change(Permission::EnvironmentsManage).await?;
    let mut db = access.db_to_change().await?;
    let id = store::add_environment(&mut db, EnvironmentKind::Staging)
        .await?
        .ok_or(Error::Conflict(
            "already_exists",
            "This project already has a staging environment.",
        ))?;
    // It starts with the types of production, so websites can filter there by the same fields.
    let place = (id, EnvironmentKind::Staging);
    let schema = types::schema_in(&mut db, place.0, place.1).await?;
    for of in schema.0.values() {
        values::settle(&mut db, place, None, (of, of.version), access.user()).await?;
    }
    access
        .record(&mut db, Action::EnvironmentAdded, ("environment", id.0))
        .await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, all_environments(&access).await?))
}

/// Choose the website that shows drafts.
///
/// Needs `environments.manage`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/environments/{environment_id}", tag = "Environments", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path)), request_body = ChangeEnvironment, responses(
    (status = 200, body = Environments),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change_environment(
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
    Json(input): Json<ChangeEnvironment>,
) -> Result<Json<Environments>, Error> {
    access.may_change(Permission::EnvironmentsManage).await?;
    let mut db = access.db_to_change().await?;
    let kind = store::environment_kind(&mut db, id)
        .await?
        .ok_or(Error::NotFound)?;
    let origin = input.preview_origin.as_deref().map(str::trim);
    let origin = origin
        .map(|origin| origin.trim_end_matches('/'))
        .filter(|origin| !origin.is_empty());
    if let Some(origin) = origin
        && !store::is_origin(&mut db, id, kind, origin).await?
    {
        return Err(Error::InvalidFields(vec![(
            "preview_origin",
            "not_verified",
        )]));
    }
    store::set_preview_origin(&mut db, id, origin).await?;
    access
        .record(&mut db, Action::EnvironmentChanged, ("environment", id.0))
        .await?;
    db.commit().await?;
    all_environments(&access).await
}

async fn set_archived(
    access: ProjectAccess,
    id: EnvironmentId,
    archived: bool,
) -> Result<Json<Environments>, Error> {
    access.may_change(Permission::EnvironmentsManage).await?;
    let mut db = access.db_to_change().await?;
    let kind = store::environment_kind(&mut db, id)
        .await?
        .ok_or(Error::NotFound)?;
    if kind != EnvironmentKind::Staging {
        return Err(Error::Conflict(
            "always_there",
            "Production and development cannot be archived.",
        ));
    }
    if store::archive_environment(&mut db, id, archived).await? {
        let action = if archived {
            Action::EnvironmentArchived
        } else {
            Action::EnvironmentReopened
        };
        access
            .record(&mut db, action, ("environment", id.0))
            .await?;
    }
    db.commit().await?;
    all_environments(&access).await
}

/// Archive staging. Its websites and keys stop.
///
/// Needs `environments.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/environments/{environment_id}/archive", tag = "Environments", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path)), responses(
    (status = 200, body = Environments),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`always_there` or `project_archived`")
))]
pub async fn archive_environment(
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
) -> Result<Json<Environments>, Error> {
    set_archived(access, id, true).await
}

/// Open staging again.
///
/// Needs `environments.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/environments/{environment_id}/reopen", tag = "Environments", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path)), responses(
    (status = 200, body = Environments),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`always_there` or `project_archived`")
))]
pub async fn reopen_environment(
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
) -> Result<Json<Environments>, Error> {
    set_archived(access, id, false).await
}

/// The websites of a project.
///
/// Needs `websites.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/websites", tag = "Websites", params(("project" = String, Path)), responses(
    (status = 200, body = Websites),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(access: ProjectAccess) -> Result<Json<Websites>, Error> {
    access.may(Permission::WebsitesRead).await?;
    let mut db = access.db().await?;
    Ok(Json(Websites {
        websites: store::list(&mut db).await?,
    }))
}

/// One website.
///
/// Needs `websites.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/websites/{website_id}", tag = "Websites", params(("project" = String, Path), ("website_id" = WebsiteId, Path)), responses(
    (status = 200, body = Website),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read(access: ProjectAccess, Id(id): Id<WebsiteId>) -> Result<Json<Website>, Error> {
    access.may(Permission::WebsitesRead).await?;
    let mut db = access.db().await?;
    let website = store::read(&mut db, id).await?;
    Ok(Json(website.ok_or(Error::NotFound)?))
}

/// Empty for none.
fn website_name(text: &str) -> Result<String, &'static str> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    fields::name(text)
}

/// Add a website. The answer holds the DNS record that proves the name is yours.
///
/// Needs `websites.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/websites", tag = "Websites", params(("project" = String, Path)), request_body = AddWebsite, responses(
    (status = 201, body = Website),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`limit_reached`, `already_added`, `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn add(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<AddWebsite>,
) -> Result<(StatusCode, Json<Website>), Error> {
    access.may_change(Permission::WebsitesManage).await?;
    let mut form = Form::default();
    let host = form.read("host", host::parse(&input.host));
    let name = form.read("name", website_name(&input.name));
    let (Some(host), Some(name)) = (host, name) else {
        return Err(form.refuse());
    };
    let project = access.project.id;
    app.limit("website", &project.0.to_string(), 20, DAY)
        .await?;
    let mut db = access.db_to_count().await?;
    let environment = open_environment(&mut db, input.environment).await?;
    let most = usage::store::limits(&mut db, &app.settings.limits)
        .await?
        .websites;
    let used = store::count(&mut db).await?;
    if used >= most.into() {
        return Err(Error::LimitReached(Full::Websites(used, most)));
    }
    let id = store::add(&mut db, environment, &host, &name)
        .await?
        .ok_or(Error::Conflict(
            "already_added",
            "This project already has this website.",
        ))?;
    let task = Task::CheckWebsite {
        project,
        website: id,
    };
    outbox::add_task(&mut db, task, None).await?;
    access
        .record(&mut db, Action::WebsiteAdded, ("website", id.0))
        .await?;
    let website = store::read(&mut db, id).await?.ok_or(Error::Internal)?;
    db.commit().await?;
    Ok((StatusCode::CREATED, Json(website)))
}

pub async fn open_environment(
    db: &mut crate::modules::projects::access::ProjectDb,
    kind: EnvironmentKind,
) -> Result<EnvironmentId, Error> {
    let environment = store::environment(db, kind)
        .await?
        .ok_or_else(|| Error::InvalidFields(vec![("environment", "unknown")]))?;
    if environment.archived {
        return Err(Error::Conflict(
            "environment_archived",
            "This environment is archived.",
        ));
    }
    Ok(environment.id)
}

/// Change the name, make it the main website, or move it to another environment. The DNS proof stays valid.
/// After a move its pages read the new environment from the next request on. Keys do not move with it.
///
/// Needs `websites.manage`. A move from or to production also needs `keys.manage` and `keys.manage_production`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/websites/{website_id}", tag = "Websites", params(("project" = String, Path), ("website_id" = WebsiteId, Path)), request_body = ChangeWebsite, responses(
    (status = 200, body = Website),
    (status = 403, body = ErrorBody, description = "`permission_denied`. Or `step_up_required` for a move: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change(
    access: ProjectAccess,
    Id(id): Id<WebsiteId>,
    Json(input): Json<ChangeWebsite>,
) -> Result<Json<Website>, Error> {
    access.may_change(Permission::WebsitesManage).await?;
    let mut form = Form::default();
    let name = input.name.as_deref().map(website_name).transpose();
    let Some(name) = form.read("name", name) else {
        return Err(form.refuse());
    };
    let before = store::read(&mut access.db().await?, id).await?;
    let before = before.map(|website| website.environment);
    let target = input
        .environment
        .filter(|target| before.is_some_and(|before| before != *target));
    if let Some(target) = target {
        // It decides who reads what is live, like a key of production does.
        if [Some(target), before].contains(&Some(EnvironmentKind::Production)) {
            access.may_manage_keys(EnvironmentKind::Production).await?;
        }
        access.person.checked()?;
    }
    // One change at a time, so that two websites cannot both become the main one.
    let mut db = access.db_to_count().await?;
    let website = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    if Some(website.environment) != before {
        // The rights above were asked for another move.
        return Err(Error::Conflict(
            "changed_meanwhile",
            "Somebody else moved this website a moment ago. Look at it again.",
        ));
    }
    let name = name.filter(|name| *name != website.name);
    let main = input.main.filter(|main| *main != website.main);
    if let Some(name) = &name {
        store::rename(&mut db, id, name).await?;
    }
    if let Some(main) = main {
        store::set_main(&mut db, id, main).await?;
    }
    if name.is_some() || main.is_some() {
        access
            .record(&mut db, Action::WebsiteChanged, ("website", id.0))
            .await?;
    }
    if let Some(target) = target {
        let environment = open_environment(&mut db, target).await?;
        store::move_to(&mut db, id, environment).await?;
        let moved = Action::WebsiteMoved(website.environment, target);
        access.record(&mut db, moved, ("website", id.0)).await?;
    }
    let website = store::read(&mut db, id).await?.ok_or(Error::Internal)?;
    db.commit().await?;
    Ok(Json(website))
}

async fn check_limit(app: &App, id: WebsiteId) -> Result<(), Error> {
    app.limit("website-check", &id.0.to_string(), 10, 10 * MINUTE)
        .await
}

/// Look for the DNS record now. The result shows on the website a moment later.
///
/// Needs `websites.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/websites/{website_id}/check", tag = "Websites", params(("project" = String, Path), ("website_id" = WebsiteId, Path)), responses(
    (status = 202, body = Website, description = "As it was before the check. `checked_at` changes when it is done"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`ended`: ask for a new record. Or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<WebsiteId>,
) -> Result<(StatusCode, Json<Website>), Error> {
    access.may_change(Permission::WebsitesManage).await?;
    let mut db = access.db_to_change().await?;
    let website = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    if website.state == WebsiteState::Ended {
        return Err(Error::Conflict(
            "ended",
            "The time for this record is over. Get a new one first.",
        ));
    }
    check_limit(&app, id).await?;
    let task = Task::CheckWebsite {
        project: access.project.id,
        website: id,
    };
    outbox::replace_task(&mut db, task, time::OffsetDateTime::now_utc()).await?;
    db.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(website)))
}

/// Open the website once over HTTPS. The result shows on the website a moment later.
///
/// Needs `websites.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/websites/{website_id}/check-connection", tag = "Websites", params(("project" = String, Path), ("website_id" = WebsiteId, Path)), responses(
    (status = 202, body = Website, description = "As it was before the check. `answer_checked_at` changes when it is done"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`not_verified` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check_connection(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<WebsiteId>,
) -> Result<(StatusCode, Json<Website>), Error> {
    access.may_change(Permission::WebsitesManage).await?;
    let mut db = access.db_to_change().await?;
    let website = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    if website.state != WebsiteState::Verified {
        return Err(Error::Conflict(
            "not_verified",
            "Prove first that you control this name.",
        ));
    }
    check_limit(&app, id).await?;
    let task = Task::CheckAnswer {
        project: access.project.id,
        website: id,
    };
    outbox::replace_task(&mut db, task, time::OffsetDateTime::now_utc()).await?;
    db.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(website)))
}

/// Start the proof again with a new record. The old record proves nothing any more.
///
/// Needs `websites.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/websites/{website_id}/new-record", tag = "Websites", params(("project" = String, Path), ("website_id" = WebsiteId, Path)), responses(
    (status = 200, body = Website),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`still_verified` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn new_record(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<WebsiteId>,
) -> Result<Json<Website>, Error> {
    access.may_change(Permission::WebsitesManage).await?;
    let project = access.project.id;
    let mut db = access.db_to_change().await?;
    let website = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    if website.state == WebsiteState::Verified {
        return Err(Error::Conflict(
            "still_verified",
            "This website is verified, so it needs no new record.",
        ));
    }
    app.limit("website", &project.0.to_string(), 20, DAY)
        .await?;
    store::start_again(&mut db, id).await?;
    let task = Task::CheckWebsite {
        project,
        website: id,
    };
    outbox::replace_task(&mut db, task, time::OffsetDateTime::now_utc()).await?;
    let website = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(website))
}

/// Remove a website. Its pages stop reading at once.
///
/// Needs `websites.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/websites/{website_id}", tag = "Websites", params(("project" = String, Path), ("website_id" = WebsiteId, Path)), responses(
    (status = 204, description = "Removed"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn remove(access: ProjectAccess, Id(id): Id<WebsiteId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::WebsitesManage).await?;
    let mut db = access.db_to_change().await?;
    if !store::remove(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    access
        .record(&mut db, Action::WebsiteRemoved, ("website", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
