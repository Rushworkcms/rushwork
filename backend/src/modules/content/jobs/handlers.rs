use axum::{Json, extract::State};

use super::{
    dto::{JobKind, JobState, TypeJob, TypeJobs},
    store,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::limiter::HOUR,
    modules::{
        audit::Action,
        content::{builder::Numbered, handlers::may_see_types, types},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{JobId, TypeId},
            permission::Permission,
        },
    },
};

/// Starting work costs the server more than asking for it (ASVS 2.4.1).
pub async fn limit(app: &App, access: &ProjectAccess) -> Result<(), Error> {
    app.limit("type-job", &access.user().0.to_string(), 10, HOUR)
        .await
}

async fn one(db: &mut ProjectDb, of: TypeId, id: JobId) -> Result<TypeJob, Error> {
    let jobs = store::list(db, of).await?;
    jobs.into_iter()
        .find(|job| job.id == id)
        .ok_or(Error::NotFound)
}

/// Work in the background after a type was published, newest first.
///
/// Needs `content.read` or `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types/{type_id}/jobs", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 200, body = TypeJobs),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list_jobs(access: ProjectAccess, Id(id): Id<TypeId>) -> Result<Json<TypeJobs>, Error> {
    may_see_types(&access).await?;
    let mut db = access.db().await?;
    let schema = types::schema(&mut db).await?;
    schema.by_id(id).ok_or(Error::NotFound)?;
    let mut jobs = store::list(&mut db, id).await?;
    if access.has(Permission::ContentRead) {
        store::name_found(&mut db, &mut jobs).await?;
    }
    Ok(Json(TypeJobs { jobs }))
}

/// Stop filling or preparing a field. Entries that are done stay as they are.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/jobs/{job_id}/stop", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), ("job_id" = JobId, Path)), responses(
    (status = 200, body = TypeJob),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`job_over`, `job_must_finish` or `project_archived`")
))]
pub async fn stop_job(access: ProjectAccess, place: Numbered) -> Result<Json<TypeJob>, Error> {
    access.may_change(Permission::TypesManage).await?;
    let (of, id) = place.job()?;
    let mut db = access.db_to_change().await?;
    let job = store::hold(&mut db, of, id).await?.ok_or(Error::NotFound)?;
    if !job.state.is_open() {
        return Err(Error::Conflict("job_over", "This work is over already."));
    }
    if job.kind == JobKind::Clean {
        return Err(Error::Conflict(
            "job_must_finish",
            "It takes private values out of what websites read, so it cannot be stopped.",
        ));
    }
    store::end(&mut db, id, JobState::Stopped, None, Some(access.user())).await?;
    access
        .record(&mut db, Action::TypeJobStopped, ("type", of.0))
        .await?;
    let job = one(&mut db, of, id).await?;
    db.commit().await?;
    Ok(Json(job))
}

/// Go on with work that stopped or failed. A filled entry is not filled again. What finds values starts over.
///
/// Needs `types.manage` and `types.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/jobs/{job_id}/retry", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), ("job_id" = JobId, Path)), responses(
    (status = 200, body = TypeJob),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`job_not_over`, `job_done`, `newer_version` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn retry_job(
    State(app): State<App>,
    access: ProjectAccess,
    place: Numbered,
) -> Result<Json<TypeJob>, Error> {
    access.may_publish_types().await?;
    limit(&app, &access).await?;
    let (of, id) = place.job()?;
    let mut db = access.db_to_change().await?;
    let schema = types::schema(&mut db).await?;
    let newest = schema.by_id(of).ok_or(Error::NotFound)?.version;
    let job = store::hold(&mut db, of, id).await?.ok_or(Error::NotFound)?;
    match job.state {
        JobState::Waiting | JobState::Running => {
            return Err(Error::Conflict("job_not_over", "It is still running."));
        }
        JobState::Finished => {
            return Err(Error::Conflict("job_done", "This work is finished."));
        }
        JobState::Failed | JobState::Stopped => {}
    }
    let newest = match job.environment_id {
        None => Some(newest),
        // That environment can have an earlier version of the type.
        Some(environment) => {
            let kind = store::environment_kind(&mut db, environment).await?;
            let kind = kind.ok_or(Error::NotFound)?;
            let there = types::schema_in(&mut db, environment, kind).await?;
            there.by_id(of).map(|of| of.version)
        }
    };
    if job.kind != JobKind::Clean && Some(job.version) != newest {
        return Err(Error::Conflict(
            "newer_version",
            "The content type has a newer version since.",
        ));
    }
    store::again(&mut db, id, access.user()).await?;
    store::wake(&mut db, of).await?;
    access
        .record(&mut db, Action::TypeJobStarted, ("type", of.0))
        .await?;
    let job = one(&mut db, of, id).await?;
    db.commit().await?;
    Ok(Json(job))
}
