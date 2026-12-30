use axum::{
    Json,
    extract::{Path, State},
};

use super::{
    dto::{Own, ProjectLimits, Usage},
    store,
};
use crate::{
    App,
    config::Limits,
    error::{Error, ErrorBody},
    form::Form,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        projects::{
            self,
            access::{ProjectAccess, ProjectDb, ServerOwner},
            permission::Permission,
        },
    },
};

/// What the project uses of this server, and how far it may go.
///
/// Needs `project.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/usage", tag = "Projects", params(("project" = String, Path)), responses(
    (status = 200, body = Usage),
    (status = 404, body = ErrorBody)
))]
pub async fn read(State(app): State<App>, access: ProjectAccess) -> Result<Json<Usage>, Error> {
    access.may(Permission::ProjectRead).await?;
    let mut db = access.db().await?;
    Ok(Json(store::usage(&mut db, &app.settings.limits).await?))
}

async fn shown(
    db: &mut ProjectDb,
    project: projects::store::Project,
    server: &Limits,
) -> Result<Json<ProjectLimits>, Error> {
    Ok(Json(ProjectLimits {
        slug: project.slug,
        name: project.name,
        usage: store::usage(db, server).await?,
        own: store::own(db).await?,
        server: server.shown(),
    }))
}

/// The limits of one project, and what it uses.
#[utoipa::path(get, path = "/api/v1/installation/projects/{project}/limits", tag = "Installation", params(("project" = String, Path)), responses(
    (status = 200, body = ProjectLimits),
    (status = 404, body = ErrorBody, description = "Unknown, or you do not run this server")
))]
pub async fn limits(
    State(app): State<App>,
    _: ServerOwner,
    Path(slug): Path<String>,
) -> Result<Json<ProjectLimits>, Error> {
    let project = projects::store::find(&app.database, &slug, false).await?;
    let project = project.ok_or(Error::NotFound)?;
    let mut db = ProjectDb::open(&app.database, project.id).await?;
    shown(&mut db, project, &app.settings.limits).await
}

/// Choose the limits of one project. They count at once, for new things only: nothing that works stops.
#[utoipa::path(patch, path = "/api/v1/installation/projects/{project}/limits", tag = "Installation", params(("project" = String, Path)), request_body = Own, responses(
    (status = 200, body = ProjectLimits),
    (status = 403, body = ErrorBody, description = "`step_up_required`"),
    (status = 404, body = ErrorBody, description = "Unknown, or you do not run this server"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. A number can be `out_of_range`")
))]
pub async fn change_limits(
    State(app): State<App>,
    client: Client,
    ServerOwner(current): ServerOwner,
    Path(slug): Path<String>,
    Json(input): Json<Own>,
) -> Result<Json<ProjectLimits>, Error> {
    let project = projects::store::find(&app.database, &slug, false).await?;
    let project = project.ok_or(Error::NotFound)?;
    let (mut form, mut fine) = (Form::default(), true);
    for (name, value, most) in [
        ("websites", input.websites, 500),
        ("keys", input.keys, 500),
        ("storage_gb", input.storage_gb, 1_000_000),
        ("per_minute", input.per_minute, 1_000_000),
        ("jobs", input.jobs, 100),
    ] {
        let fits = value.is_none_or(|value| (1..=most).contains(&value));
        fine &= form
            .read(name, fits.then_some(()).ok_or("out_of_range"))
            .is_some();
    }
    if !fine {
        return Err(form.refuse());
    }
    current.checked()?;
    let mut db = ProjectDb::open(&app.database, project.id).await?;
    // After whatever counts at this moment, and before whatever counts next.
    let project = projects::store::hold_alone(&mut db).await?;
    let project = project.ok_or(Error::NotFound)?;
    if store::own(&mut db).await? != input {
        store::change(&mut db, &input).await?;
        let target = ("project", project.id.0);
        let action = Action::ProjectLimitsChanged;
        audit::record_in(&mut db, &client, action, Some(current.user), target).await?;
    }
    let answer = shown(&mut db, project, &app.settings.limits).await?;
    db.commit().await?;
    Ok(answer)
}
