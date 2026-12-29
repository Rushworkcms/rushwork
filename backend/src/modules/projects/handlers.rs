use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};

use super::{
    access::{Member, ProjectAccess, ProjectDb, ServerOwner},
    dto::{
        After, Before, CreateProject, DeleteProject, Erased, Overview, ProjectDetails, ProjectRow,
        Projects, RenameProject, ServerProject, ServerProjects,
    },
    permission::Permission,
    service, store,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::{client::Client, limiter::DAY},
    modules::{
        audit::{self, Action, ProjectActivity},
        auth::{domain::fields, handlers::Current, infrastructure::two_step},
    },
    workers::outbox::ProjectNews,
};

const PER_PAGE: usize = 50;

fn one_more(most: usize) -> Result<i64, Error> {
    i64::try_from(most + 1).map_err(|_| Error::Internal)
}

/// Your projects.
#[utoipa::path(get, path = "/api/v1/projects", tag = "Projects", params(After), responses(
    (status = 200, body = Projects, description = "By name, 50 at a time"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn list(
    State(app): State<App>,
    current: Current,
    Query(page): Query<After>,
) -> Result<Json<Projects>, Error> {
    let after = page.after.as_deref();
    let mut found = store::mine(&app.database, current.user, after, one_more(PER_PAGE)?).await?;
    let more = found.len() > PER_PAGE;
    found.truncate(PER_PAGE);

    // Row security shows one project at a time, so each is opened for its role and size.
    let mut projects = Vec::with_capacity(found.len());
    for project in found {
        let mut db = ProjectDb::open(&app.database, project.id).await?;
        let Some(membership) = store::membership(&mut db, current.user).await? else {
            continue;
        };
        projects.push(ProjectRow {
            state: project.state_name(),
            state_since: project.state_since(),
            slug: project.slug,
            name: project.name,
            role: membership.role,
            owner: membership.owner,
            members: store::members(&mut db).await?,
            joined_at: membership.joined_at,
        });
    }
    let mut deleted = Vec::new();
    if after.is_none() {
        for (id, project) in store::deleted(&app.database, current.user).await? {
            let mut db = ProjectDb::open(&app.database, id).await?;
            if store::membership(&mut db, current.user)
                .await?
                .is_some_and(|found| found.owner)
            {
                deleted.push(project);
            }
        }
    }
    Ok(Json(Projects {
        projects,
        more,
        deleted,
    }))
}

/// Create a project. You become its owner.
#[utoipa::path(post, path = "/api/v1/projects", tag = "Projects", request_body = CreateProject, responses(
    (status = 201, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`two_step_required`: owners need two-step codes"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn create(
    State(app): State<App>,
    client: Client,
    current: Current,
    Json(input): Json<CreateProject>,
) -> Result<(StatusCode, Json<ProjectDetails>), Error> {
    if !two_step::is_on(&app.database, current.user).await? {
        return Err(Error::TwoStepRequired);
    }
    app.limit("project", &current.user.0.to_string(), 10, DAY)
        .await?;
    let slug = service::create(&app, &client, current.user, &input).await?;
    let member = Member::find(&app, client, current, &slug, false).await?;
    Ok((StatusCode::CREATED, details(&member).await?))
}

async fn details(member: &Member) -> Result<Json<ProjectDetails>, Error> {
    let mut db = member.db().await?;
    // An app has no membership, and no role.
    let membership = store::membership(&mut db, member.user()).await?;
    let (role, owner) = membership.map_or_else(
        || (String::new(), false),
        |membership| (membership.role, membership.owner),
    );
    let project = store::read(&mut db).await?.ok_or(Error::NotFound)?;
    let owners = store::owners(&mut db).await?;
    Ok(Json(ProjectDetails {
        state: project.state_name(),
        state_since: project.state_since(),
        slug: project.slug,
        name: project.name,
        role,
        owner,
        permissions: member.permissions().iter().copied().collect(),
        owners: owners.into_iter().map(|(_, name)| name).collect(),
    }))
}

/// One project, and what you may do in it.
///
/// Needs `project.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`project_suspended` or `two_step_required`"),
    (status = 404, body = ErrorBody, description = "Unknown, deleted, or not yours")
))]
pub async fn read(access: ProjectAccess) -> Result<Json<ProjectDetails>, Error> {
    access.may(Permission::ProjectRead).await?;
    details(&access).await
}

/// What is set up, and what needs somebody.
///
/// Needs `project.read`. The parts about websites, keys and people are there only if you may see them.
#[utoipa::path(get, path = "/api/v1/projects/{project}/overview", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = Overview),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn overview(access: ProjectAccess) -> Result<Json<Overview>, Error> {
    access.may(Permission::ProjectRead).await?;
    let mut db = access.db().await?;
    let mut overview = Overview {
        environments: store::environments(&mut db).await?,
        ..Overview::default()
    };
    if access.has(Permission::MembersRead) {
        overview.people = Some(store::people(&mut db).await?);
    }
    if access.has(Permission::WebsitesRead) {
        overview.websites = Some(store::websites(&mut db).await?);
    }
    if access.has(Permission::KeysRead) {
        overview.keys = Some(store::keys(&mut db).await?);
    }
    Ok(Json(overview))
}

/// Change the name.
///
/// Needs `project.settings.update`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}", tag = "Projects", params(("project" = String, Path)), request_body = RenameProject, responses(
    (status = 200, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn rename(
    access: ProjectAccess,
    Json(input): Json<RenameProject>,
) -> Result<Json<ProjectDetails>, Error> {
    access.may_change(Permission::SettingsUpdate).await?;
    let mut form = Form::default();
    let Some(name) = form.read("name", fields::name(&input.name)) else {
        return Err(form.refuse());
    };
    let mut db = access.db().await?;
    store::rename(&mut db, &name).await?;
    let id = access.project.id.0;
    access
        .record(&mut db, Action::ProjectRenamed, ("project", id))
        .await?;
    db.commit().await?;
    details(&access).await
}

/// Make it read-only. Its API keys stop.
///
/// Only for owners.
#[utoipa::path(post, path = "/api/v1/projects/{project}/archive", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`permission_denied`: only owners"),
    (status = 404, body = ErrorBody)
))]
pub async fn archive(access: ProjectAccess) -> Result<Json<ProjectDetails>, Error> {
    access.is_owner()?;
    let mut db = access.db().await?;
    if store::archive(&mut db, access.user()).await? {
        let id = access.project.id.0;
        access
            .record(&mut db, Action::ProjectArchived, ("project", id))
            .await?;
    }
    db.commit().await?;
    details(&access).await
}

/// Undo archiving.
///
/// Only for owners.
#[utoipa::path(post, path = "/api/v1/projects/{project}/reopen", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`permission_denied`: only owners"),
    (status = 404, body = ErrorBody)
))]
pub async fn reopen(access: ProjectAccess) -> Result<Json<ProjectDetails>, Error> {
    access.is_owner()?;
    let mut db = access.db().await?;
    if store::reopen(&mut db).await? {
        let id = access.project.id.0;
        access
            .record(&mut db, Action::ProjectReopened, ("project", id))
            .await?;
    }
    db.commit().await?;
    details(&access).await
}

/// Close it for everyone. An owner can restore it for 30 days, then it is erased.
///
/// Only for owners.
#[utoipa::path(delete, path = "/api/v1/projects/{project}", tag = "Projects", params(("project" = String, Path)), request_body = DeleteProject, responses(
    (status = 200, body = Erased),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: the name does not match"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn delete(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<DeleteProject>,
) -> Result<Json<Erased>, Error> {
    access.is_owner()?;
    access.person.checked()?;
    if input.name.trim() != access.project.name {
        return Err(Error::InvalidFields(vec![("name", "other_name")]));
    }
    app.limit("project-delete", &access.user().0.to_string(), 3, DAY)
        .await?;
    let erase_at = service::delete(&access).await?;
    Ok(Json(Erased { erase_at }))
}

/// Bring back a deleted project.
///
/// Only for owners.
#[utoipa::path(post, path = "/api/v1/projects/{project}/restore", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Not deleted, erased already, or not yours")
))]
pub async fn restore(
    State(app): State<App>,
    client: Client,
    current: Current,
    Path(slug): Path<String>,
) -> Result<Json<ProjectDetails>, Error> {
    let member = Member::find(&app, client, current, &slug, true).await?;
    // Everybody else gets the answer of a project that does not exist.
    member.is_owner().map_err(|_| Error::NotFound)?;
    if !member.person.two_step {
        return Err(Error::TwoStepRequired);
    }
    member.person.checked()?;
    let mut db = member.db().await?;
    if !store::restore(&mut db).await? {
        return Err(Error::NotFound);
    }
    let id = member.project.id.0;
    member
        .record(&mut db, Action::ProjectRestored, ("project", id))
        .await?;
    db.commit().await?;
    details(&member).await
}

/// What happened in the project, newest first, 50 at a time.
///
/// Needs `project.settings.update`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/activity", tag = "Projects", params(("project" = String, Path), Before), responses(
    (status = 200, body = ProjectActivity),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn activity(
    access: ProjectAccess,
    Query(page): Query<Before>,
) -> Result<Json<ProjectActivity>, Error> {
    access.may(Permission::SettingsUpdate).await?;
    let mut db = access.db().await?;
    Ok(Json(
        audit::in_project(&mut db, page.before, PER_PAGE).await?,
    ))
}

async fn on_server(app: &App, project: store::Project) -> Result<ServerProject, Error> {
    let mut db = ProjectDb::open(&app.database, project.id).await?;
    let owners = store::owners(&mut db).await?;
    Ok(ServerProject {
        state: project.state_name(),
        state_since: project.state_since(),
        slug: project.slug,
        name: project.name,
        owners: owners.into_iter().map(|(_, name)| name).collect(),
        members: store::members(&mut db).await?,
    })
}

/// Every project on this server, without its content.
#[utoipa::path(get, path = "/api/v1/installation/projects", tag = "Installation", params(After), responses(
    (status = 200, body = ServerProjects),
    (status = 404, body = ErrorBody, description = "You do not run this server")
))]
pub async fn all(
    State(app): State<App>,
    _: ServerOwner,
    Query(page): Query<After>,
) -> Result<Json<ServerProjects>, Error> {
    let mut found = store::all(&app.database, page.after.as_deref(), one_more(PER_PAGE)?).await?;
    let more = found.len() > PER_PAGE;
    found.truncate(PER_PAGE);
    let mut projects = Vec::with_capacity(found.len());
    for project in found {
        projects.push(on_server(&app, project).await?);
    }
    Ok(Json(ServerProjects { projects, more }))
}

async fn close(
    app: &App,
    client: &Client,
    current: &Current,
    slug: &str,
    suspended: bool,
) -> Result<Json<ServerProject>, Error> {
    current.checked()?;
    let project = store::find(&app.database, slug, false)
        .await?
        .ok_or(Error::NotFound)?;
    let mut db = ProjectDb::open(&app.database, project.id).await?;
    if store::suspend(&mut db, suspended).await? {
        let (action, news) = if suspended {
            (Action::ProjectSuspended, ProjectNews::Suspended)
        } else {
            (Action::ProjectOpened, ProjectNews::Opened)
        };
        service::tell_owners(&mut db, news).await?;
        let target = ("project", project.id.0);
        audit::record_in(&mut db, client, action, Some(current.user), target).await?;
    }
    let project = store::read(&mut db).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(on_server(app, project).await?))
}

/// Close a project for everyone in it. Nothing is erased.
#[utoipa::path(post, path = "/api/v1/installation/projects/{project}/suspend", tag = "Installation", params(("project" = String, Path)), responses(
    (status = 200, body = ServerProject),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Unknown, or you do not run this server")
))]
pub async fn suspend(
    State(app): State<App>,
    client: Client,
    ServerOwner(current): ServerOwner,
    Path(slug): Path<String>,
) -> Result<Json<ServerProject>, Error> {
    close(&app, &client, &current, &slug, true).await
}

/// Open a suspended project again.
#[utoipa::path(post, path = "/api/v1/installation/projects/{project}/open", tag = "Installation", params(("project" = String, Path)), responses(
    (status = 200, body = ServerProject),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Unknown, or you do not run this server")
))]
pub async fn open(
    State(app): State<App>,
    client: Client,
    ServerOwner(current): ServerOwner,
    Path(slug): Path<String>,
) -> Result<Json<ServerProject>, Error> {
    close(&app, &client, &current, &slug, false).await
}
