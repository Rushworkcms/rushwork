use axum::{
    Json,
    extract::{Path, Query, State},
    http::StatusCode,
};
use time::OffsetDateTime;

use super::{
    access::{Member, ProjectAccess, ProjectDb, ServerOwner},
    dto::{
        After, Before, ChangeProject, CreateProject, DeleteProject, Erased, NameSearch, Overview,
        ProjectDetails, ProjectName, ProjectNames, ProjectRow, Projects, ProjectsQuery,
        ServerProject, ServerProjects, Sort,
    },
    permission::Permission,
    service,
    settings::{self, ChangeSettings, Settings},
    store::{self, Order, Place, Wanted},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::{client::Client, limiter::DAY},
    modules::{
        audit::{self, Action, ProjectActivity},
        auth::{domain::fields, handlers::Current, infrastructure::two_step},
        content::handlers::sentence,
        media::moves,
        websites::{self, dto::EnvironmentKind},
    },
    workers::outbox::ProjectNews,
};

const PER_PAGE: usize = 50;
/// On the overview.
const RECENT: usize = 5;

fn one_more(most: usize) -> Result<i64, Error> {
    i64::try_from(most + 1).map_err(|_| Error::Internal)
}

/// Text in which every person looks for something, or nothing when it is empty.
fn searched(text: Option<&str>) -> Option<&str> {
    text.map(str::trim).filter(|text| !text.is_empty())
}

/// `after` is the page address, a dot and the value that the list is sorted by.
/// A page address has no dot in it, and a name can.
fn after(text: Option<&str>) -> Result<Option<Place<String>>, Error> {
    let place = text.map(|text| {
        let (slug, value) = text.split_once('.').ok_or(Error::BadRequest)?;
        // PostgreSQL takes no text with this character.
        if value.contains('\0') || slug.contains('\0') {
            return Err(Error::BadRequest);
        }
        Ok(Place {
            slug: slug.to_owned(),
            value: value.to_owned(),
        })
    });
    place.transpose()
}

fn after_time(text: Option<&str>) -> Result<Option<Place<OffsetDateTime>>, Error> {
    let place = after(text)?.map(|Place { slug, value }| {
        let micros: i64 = value.parse().map_err(|_| Error::BadRequest)?;
        let value = OffsetDateTime::from_unix_timestamp_nanos(i128::from(micros) * 1000);
        let value = value.map_err(|_| Error::BadRequest)?;
        Ok::<_, Error>(Place { slug, value })
    });
    place.transpose()
}

fn next_after_time(slug: &str, at: OffsetDateTime) -> String {
    format!("{slug}.{}", at.unix_timestamp_nanos() / 1000)
}

/// Your projects.
#[utoipa::path(get, path = "/api/v1/projects", tag = "Projects", params(ProjectsQuery), responses(
    (status = 200, body = Projects, description = "50 at a time"),
    (status = 400, body = ErrorBody, description = "`bad_request`: an unknown state or order"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn list(
    State(app): State<App>,
    current: Current,
    Query(query): Query<ProjectsQuery>,
) -> Result<Json<Projects>, Error> {
    let from = query.after.as_deref();
    let search = searched(query.search.as_deref());
    let wanted = Wanted {
        user: current.user,
        search,
        state: query.state,
        order: match query.sort {
            Sort::Name => Order::Name(after(from)?),
            Sort::Created => Order::Created(after_time(from)?),
            Sort::LastActivity => Order::Active(after_time(from)?),
        },
        most: one_more(PER_PAGE)?,
    };
    let mut found = store::mine(&app.database, wanted).await?;
    let more = found.len() > PER_PAGE;
    found.truncate(PER_PAGE);
    let last = found.last().filter(|_| more);
    let next = last.map(|last| match query.sort {
        Sort::Name => format!("{}.{}", last.project.slug, last.project.name),
        Sort::Created => next_after_time(&last.project.slug, last.project.created_at),
        Sort::LastActivity => next_after_time(&last.project.slug, last.active_at),
    });
    let projects = found.into_iter().map(|mine| {
        let permissions = mine.permissions();
        ProjectRow {
            state: mine.project.state(),
            state_since: mine.project.state_since(),
            // ASVS 8.2.3: the list shows a field only to those who could also open its page.
            website: mine
                .website
                .filter(|_| permissions.contains(&Permission::WebsitesRead)),
            environment: mine.environment.unwrap_or(EnvironmentKind::Development),
            last_activity_at: mine.active_at,
            slug: mine.project.slug,
            name: mine.project.name,
            role: mine.role,
            owner: mine.owner,
            members: mine.members,
            joined_at: mine.joined_at,
            permissions: permissions.into_iter().collect(),
        }
    });
    let projects = projects.collect();
    let deleted = if from.is_none() && search.is_none() && query.state.is_none() {
        store::deleted(&app.database, current.user).await?
    } else {
        Vec::new()
    };
    Ok(Json(Projects {
        projects,
        next,
        deleted,
    }))
}

/// The names of your projects, for choosing one.
#[utoipa::path(get, path = "/api/v1/projects/names", tag = "Projects", params(NameSearch), responses(
    (status = 200, body = ProjectNames, description = "By name, the first 50"),
    (status = 401, body = ErrorBody, description = "`not_signed_in`")
))]
pub async fn names(
    State(app): State<App>,
    current: Current,
    Query(query): Query<NameSearch>,
) -> Result<Json<ProjectNames>, Error> {
    let search = searched(query.search.as_deref());
    let most = one_more(PER_PAGE)?;
    let mut found = store::names(&app.database, current.user, search, most).await?;
    let more = found.len() > PER_PAGE;
    found.truncate(PER_PAGE);
    let projects = found.into_iter().map(|project| ProjectName {
        state: project.state(),
        slug: project.slug,
        name: project.name,
    });
    Ok(Json(ProjectNames {
        projects: projects.collect(),
        more,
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
    let environments = websites::store::places(&mut db).await?;
    Ok(Json(ProjectDetails {
        state: project.state(),
        state_since: project.state_since(),
        slug: project.slug,
        name: project.name,
        description: project.description,
        role,
        owner,
        permissions: member.permissions().iter().copied().collect(),
        environments,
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
/// Needs `project.read`. The parts about content, websites, keys, people and activity are there only if you may see them.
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
    if access.has(Permission::ContentRead) {
        overview.content = Some(store::content(&mut db).await?);
    }
    if access.has(Permission::SettingsUpdate) {
        overview.recent = Some(audit::in_project(&mut db, None, RECENT).await?.events);
    }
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

/// Change the name or the description. What is missing stays as it is.
///
/// Needs `project.settings.update`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}", tag = "Projects", params(("project" = String, Path)), request_body = ChangeProject, responses(
    (status = 200, body = ProjectDetails),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change(
    access: ProjectAccess,
    Json(input): Json<ChangeProject>,
) -> Result<Json<ProjectDetails>, Error> {
    access.may_change(Permission::SettingsUpdate).await?;
    let mut form = Form::default();
    let name = form.read("name", input.name.as_deref().map(fields::name).transpose());
    let description = form.read(
        "description",
        input.description.as_deref().map(sentence).transpose(),
    );
    let (Some(name), Some(description)) = (name, description) else {
        return Err(form.refuse());
    };
    let mut db = access.db_to_count().await?;
    let target = ("project", access.project.id.0);
    if let Some(name) = name {
        store::rename(&mut db, &name).await?;
        access
            .record(&mut db, Action::ProjectRenamed, target)
            .await?;
    }
    if let Some(description) = description {
        store::describe(&mut db, &description).await?;
        access
            .record(&mut db, Action::ProjectDescribed, target)
            .await?;
    }
    db.commit().await?;
    details(&access).await
}

/// What is true for the whole project, in every environment.
///
/// Needs `project.read`. There is never a secret in it.
#[utoipa::path(get, path = "/api/v1/projects/{project}/settings", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = Settings),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn settings(access: ProjectAccess) -> Result<Json<Settings>, Error> {
    access.may(Permission::ProjectRead).await?;
    let mut db = access.db().await?;
    Ok(Json(settings::all(&mut db).await?))
}

/// Change the settings. Websites get new website defaults with their next request.
///
/// Needs `project.settings.update`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/settings", tag = "Projects", params(("project" = String, Path)), request_body = ChangeSettings, responses(
    (status = 200, body = Settings),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `files_not_ready` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `title_pattern` can be `title_missing`, `descriptions` can be `unknown_language`, and `share_picture` can be `not_a_picture`")
))]
pub async fn change_settings(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<ChangeSettings>,
) -> Result<Json<Settings>, Error> {
    access.may_change(Permission::SettingsUpdate).await?;
    let settings = moves::with_copies(
        &app.database,
        app.storage.as_ref(),
        access.project.id,
        moves::FOR_A_PERSON,
        || change_settings_once(&access, input.clone()),
    )
    .await?;
    Ok(Json(settings))
}

async fn change_settings_once(
    access: &ProjectAccess,
    input: ChangeSettings,
) -> Result<Settings, Error> {
    let mut db = access.db_to_count().await?;
    let target = ("project", access.project.id.0);
    if let Some(mut change) = input.website {
        change.value = settings::check_website(&mut db, change.value).await?;
        settings::save_website(&mut db, access.user(), &change).await?;
        access
            .record(&mut db, Action::WebsiteDefaultsChanged, target)
            .await?;
    }
    if let Some(change) = input.content {
        settings::save_content(&mut db, access.user(), &change).await?;
        access
            .record(&mut db, Action::ContentDefaultsChanged, target)
            .await?;
    }
    let settings = settings::all(&mut db).await?;
    db.commit().await?;
    Ok(settings)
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
        state: project.state(),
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
    let from = after(page.after.as_deref())?;
    let mut found = store::all(&app.database, from, one_more(PER_PAGE)?).await?;
    let more = found.len() > PER_PAGE;
    found.truncate(PER_PAGE);
    let last = found.last().filter(|_| more);
    let next = last.map(|last| format!("{}.{}", last.slug, last.name));
    let mut projects = Vec::with_capacity(found.len());
    for project in found {
        projects.push(on_server(&app, project).await?);
    }
    Ok(Json(ServerProjects { projects, next }))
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
