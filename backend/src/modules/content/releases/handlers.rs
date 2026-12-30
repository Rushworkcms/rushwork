use std::collections::BTreeSet;

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};

use super::{
    check, compare,
    dto::{
        CheckRelease, CompareWith, Differences, EntryDifference, MovedLanguage, Release,
        ReleaseProblem, Releases, ReleasesQuery, Side, StartRelease, Summary,
    },
    sides, store,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::limiter::HOUR,
    modules::{
        audit::Action,
        content::{publishing, types},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{EnvironmentId, ReleaseId},
            permission::Permission,
        },
        websites::{self, dto::EnvironmentKind},
    },
    workers::outbox::{self, Task},
};

async fn target(db: &mut ProjectDb, id: EnvironmentId) -> Result<EnvironmentKind, Error> {
    let kind = websites::store::environment_kind(db, id).await?;
    kind.ok_or(Error::NotFound)
}

/// What another environment has that this one does not: types, and published entries.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/environments/{environment_id}/promotions", tag = "Releases", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path, description = "Where a release would go"), CompareWith), responses(
    (status = 200, body = Differences),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `from` is the same environment, or the project has none like it")
))]
pub async fn compare(
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
    Query(query): Query<CompareWith>,
) -> Result<Json<Differences>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let to = target(&mut db, id).await?;
    let (from, to) = sides(&mut db, query.from, to).await?;
    Ok(Json(compare::differences(&mut db, from, to).await?))
}

/// Check a release before it starts. Nothing changes. All problems come together.
///
/// Needs `content.read`, and the rights that the release needs.
#[utoipa::path(post, path = "/api/v1/projects/{project}/environments/{environment_id}/promotions/check", tag = "Releases", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path, description = "Where the release goes")), request_body = CheckRelease, responses(
    (status = 200, body = Summary),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: nothing is chosen, too much is chosen, or a type is not known"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
    Json(input): Json<CheckRelease>,
) -> Result<Json<Summary>, Error> {
    // The answer names entries. Which other rights it needs depends on where it goes.
    access.may(Permission::ContentRead).await?;
    let to = target(&mut access.db_to_change().await?, id).await?;
    access
        .may_release(to, !input.types.is_empty(), !input.entries.is_empty())
        .await?;
    app.limit("release_check", &access.user().0.to_string(), 30, HOUR)
        .await?;
    let mut db = access.db_to_change().await?;
    let (from, to) = sides(&mut db, input.from, to).await?;
    let (work, mut problems) =
        check::collect(&mut db, from, to, &input.types, &input.entries).await?;
    let checked = check::check(&mut db, &work, async |_| Ok(())).await?;
    problems.extend(checked.problems);
    name(&mut db, &mut problems).await?;
    let released = types::schema_in(&mut db, to.id, to.kind).await?;
    let mut entries = summary_entries(&mut db, &work.entries, &checked.types).await?;
    for entry in &mut entries {
        for language in &mut entry.languages {
            let place = (entry.id.0, language.language.clone());
            language.approved_by = checked.approvals.get(&place).cloned();
        }
    }
    let seen = if problems.is_empty() {
        Some(check::seen(&work, &released)?)
    } else {
        None
    };
    Ok(Json(Summary {
        problems,
        seen,
        types: check::types_of(&mut db, &work, &released).await?,
        entries,
        only_there: store::others(&mut db, from, to).await?.1,
    }))
}

/// Start a release. The worker runs it: all of it, or nothing.
///
/// Needs `content.read`. Types need `types.manage` too, and entries `content.publish`. For production, both also need
/// `content.publish` and `content.publish_production`. The rights are asked again when it runs.
#[utoipa::path(post, path = "/api/v1/projects/{project}/environments/{environment_id}/promotions", tag = "Releases", params(("project" = String, Path), ("environment_id" = EnvironmentId, Path, description = "Where the release goes")), request_body = StartRelease, responses(
    (status = 202, body = Release, description = "The release, or the first one with this ID"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`: check it again. `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: nothing is chosen, too much is chosen, or a type is not known"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EnvironmentId>,
    Json(input): Json<StartRelease>,
) -> Result<(StatusCode, Json<Release>), Error> {
    // The answer names entries. Which other rights it needs depends on where it goes.
    access.may(Permission::ContentRead).await?;
    let to = target(&mut access.db_to_change().await?, id).await?;
    access
        .may_release(to, !input.types.is_empty(), !input.entries.is_empty())
        .await?;
    app.limit("release", &access.user().0.to_string(), 30, HOUR)
        .await?;
    let mut db = access.db_to_count().await?;
    if store::read(&mut db, input.id).await?.is_none() {
        let (from, to) = sides(&mut db, input.from, to).await?;
        let (work, gone) = check::collect(&mut db, from, to, &input.types, &input.entries).await?;
        let released = types::schema_in(&mut db, to.id, to.kind).await?;
        if !gone.is_empty() || check::seen(&work, &released)? != input.seen {
            return Err(Error::Conflict(
                "changed_meanwhile",
                "Something in this release changed after you saw the summary. Check it again.",
            ));
        }
        let entries: BTreeSet<_> = work.entries.iter().map(|one| one.entry).collect();
        store::add(&mut db, input.id, &work, entries.len(), access.user()).await?;
        let task = Task::RunRelease {
            project: db.project,
            release: input.id,
        };
        outbox::add_task(&mut db, task, None).await?;
        access
            .record(&mut db, Action::ReleaseStarted, ("release", input.id.0))
            .await?;
    }
    let release = whole(&mut db, input.id).await?;
    db.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(release)))
}

async fn summary_entries(
    db: &mut ProjectDb,
    moving: &[super::dto::Moving],
    types: &publishing::Types,
) -> Result<Vec<EntryDifference>, Error> {
    let ids: Vec<_> = moving.iter().map(|one| one.entry).collect();
    let mut titles = store::titles(db, &ids).await?;
    let mut entries = Vec::new();
    for group in moving.chunk_by(|one, next| one.entry == next.entry) {
        let first = group.first().ok_or(Error::Internal)?;
        let of = types.newest.by_id(first.type_id.into());
        entries.push(EntryDifference {
            id: first.entry.into(),
            title: titles.remove(&first.entry),
            r#type: of.ok_or(Error::Internal)?.key.clone(),
            state: if group.iter().all(|one| one.before.is_none()) {
                super::dto::Difference::New
            } else {
                super::dto::Difference::Changed
            },
            languages: group
                .iter()
                .map(|one| MovedLanguage {
                    language: one.language.clone(),
                    number: one.number,
                    before: one.before,
                    approved_by: None,
                })
                .collect(),
            published_at: first.published_at,
            needs: Vec::new(),
        });
    }
    entries.sort_by_cached_key(|entry| entry.title.as_ref().map(|title| title.to_lowercase()));
    Ok(entries)
}

/// Titles are read when somebody looks, and never saved with a problem.
async fn name(db: &mut ProjectDb, problems: &mut [ReleaseProblem]) -> Result<(), Error> {
    let ids = problems.iter().flat_map(|found| [found.entry, found.other]);
    let ids: Vec<_> = ids.flatten().map(|id| id.0).collect();
    let titles = store::titles(db, &ids).await?;
    for found in problems {
        let title = |id: Option<crate::modules::projects::ids::EntryId>| {
            id.and_then(|id| titles.get(&id.0).cloned())
        };
        found.title = title(found.entry);
        found.other_title = title(found.other);
    }
    Ok(())
}

async fn whole(db: &mut ProjectDb, id: ReleaseId) -> Result<Release, Error> {
    let release = store::read(db, id).await?.ok_or(Error::NotFound)?;
    let mut problems = store::problems(db, id).await?;
    name(db, &mut problems).await?;
    let before = if release.state == super::dto::ReleaseState::Finished {
        types::around(db, id).await?.1
    } else {
        let to = websites::store::environment(db, release.to).await?;
        let to = Side {
            id: to.ok_or(Error::Internal)?.id,
            kind: release.to,
        };
        types::schema_in(db, to.id, to.kind).await?
    };
    let moved = store::types(db, id).await?;
    let moved = moved
        .iter()
        .filter_map(|of| compare::difference(of, before.get(&of.key)));
    Ok(Release {
        problems,
        moved_types: moved.collect(),
        moved_entries: store::moved(db, id).await?,
        release,
    })
}

/// The releases of a project, the newest first, 50 for each page.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/releases", tag = "Releases", params(("project" = String, Path), ReleasesQuery), responses(
    (status = 200, body = Releases),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(
    access: ProjectAccess,
    Query(query): Query<ReleasesQuery>,
) -> Result<Json<Releases>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let rows = store::list(&mut db, query.before).await?;
    let (releases, more) = crate::modules::content::entries::cut(rows);
    Ok(Json(Releases { releases, more }))
}

/// One release: its state, how far it is, what it moves, and why it failed.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/releases/{release_id}", tag = "Releases", params(("project" = String, Path), ("release_id" = ReleaseId, Path)), responses(
    (status = 200, body = Release),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read(access: ProjectAccess, Id(id): Id<ReleaseId>) -> Result<Json<Release>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    Ok(Json(whole(&mut db, id).await?))
}
