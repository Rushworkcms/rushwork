//! Reviews, and changes that happen later.

use axum::{Json, extract::State, http::StatusCode};
use time::{Duration, OffsetDateTime};

use super::{
    document,
    dto::{AskReview, ContentType, DecideReview, Entry, MakePlan, Plans},
    entries,
    handlers::whole,
    plans::{self, New, PlannedAction},
    publishing::{self, Publication, Types, Wanted},
    reviews::{self, Decision, Version},
    types,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::limiter::MINUTE,
    modules::{
        audit::Action,
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{EntryId, PlanId},
            permission::Permission,
        },
        webhooks::{self, dto::Event, store::Data},
        websites::handlers::open_environment,
    },
    workers::outbox::{self, Task},
};

fn note(field: &'static str, text: &str) -> Result<String, Error> {
    let text = text.trim();
    let problem = if text.chars().count() > 1000 {
        "too_long"
    } else if !document::writable(text, true) {
        "invalid_text"
    } else {
        return Ok(text.to_owned());
    };
    Err(Error::InvalidFields(vec![(field, problem)]))
}

/// Holds the entry, and makes sure that the version is the one that the person saw.
async fn hold_newest(db: &mut ProjectDb, version: &Version<'_>) -> Result<ContentType, Error> {
    let head = entries::hold(db, version.entry)
        .await?
        .ok_or(Error::NotFound)?;
    if head.deleted {
        return Err(publishing::deleted());
    }
    let newest = entries::document(db, version.entry, version.language, None).await?;
    let (newest, _) =
        newest.ok_or_else(|| Error::InvalidFields(vec![("language", "not_written")]))?;
    if newest != version.number {
        return Err(Error::Conflict(
            "changed_meanwhile",
            "Someone saved a newer version. Read it first.",
        ));
    }
    let schema = types::schema(db).await?;
    let of = schema.0.into_values().find(|of| of.id == head.type_id);
    of.ok_or(Error::Internal)
}

/// Ask someone else to look at the newest version of one language.
///
/// Needs `content.update`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/review", tag = "Reviews and plans", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = AskReview, responses(
    (status = 200, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `entry_deleted` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn ask_review(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<AskReview>,
) -> Result<Json<Entry>, Error> {
    access.may_change(Permission::ContentUpdate).await?;
    let text = note("note", &input.note)?;
    app.limit("review", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    let version = Version {
        entry: id,
        language: &input.language,
        number: input.number,
    };
    let of = hold_newest(&mut db, &version).await?;
    if reviews::ask(&mut db, &version, &text, access.user()).await? {
        access
            .record(&mut db, Action::ReviewAsked, ("entry", id.0))
            .await?;
        let data = about(&of, &version);
        webhooks::store::tell(&mut db, Event::ReviewAsked, data).await?;
    }
    let entry = whole(&mut db, id, access.user()).await?;
    db.commit().await?;
    Ok(Json(entry))
}

fn about<'a>(of: &'a ContentType, version: &Version<'a>) -> Data<'a> {
    Data {
        entry: Some(version.entry),
        of: &of.key,
        language: Some(version.language),
        number: Some(version.number),
        ..Data::default()
    }
}

/// Approve the newest version of one language, or ask for changes.
///
/// Needs `content.review`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/review/decision", tag = "Reviews and plans", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = DecideReview, responses(
    (status = 200, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`own_version`: nobody approves what they wrote. `changed_meanwhile`, `entry_deleted` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn decide_review(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<DecideReview>,
) -> Result<Json<Entry>, Error> {
    access.may_change(Permission::ContentReview).await?;
    let text = note("answer", &input.answer)?;
    app.limit("review", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    let version = Version {
        entry: id,
        language: &input.language,
        number: input.number,
    };
    let of = hold_newest(&mut db, &version).await?;
    if input.decision == Decision::Approved
        && reviews::wrote(&mut db, &version, access.user()).await?
    {
        return Err(Error::Conflict(
            "own_version",
            "You wrote this version, so someone else has to approve it.",
        ));
    }
    reviews::decide(&mut db, &version, input.decision, &text, access.user()).await?;
    access
        .record(&mut db, Action::ReviewDecided, ("entry", id.0))
        .await?;
    let data = Data {
        decision: Some(input.decision.name()),
        ..about(&of, &version)
    };
    webhooks::store::tell(&mut db, Event::ReviewDecided, data).await?;
    let entry = whole(&mut db, id, access.user()).await?;
    db.commit().await?;
    Ok(Json(entry))
}

/// Publish a version, or take an entry offline, at a time that you choose.
///
/// Needs `content.publish`, and for production also `content.publish_production`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/plans", tag = "Reviews and plans", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = MakePlan, responses(
    (status = 201, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`review_needed`, `changed_meanwhile`, `main_language_first`, `entry_deleted`, `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_content` with a list of `problems`, or `invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn make_plan(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<MakePlan>,
) -> Result<(StatusCode, Json<Entry>), Error> {
    access.may_publish(input.environment).await?;
    app.limit("plan", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let now = OffsetDateTime::now_utc();
    if input.at <= now {
        return Err(Error::InvalidFields(vec![("at", "in_the_past")]));
    }
    if input.at > now + Duration::days(366) {
        return Err(Error::InvalidFields(vec![("at", "too_late")]));
    }
    let number = match (input.action, input.number) {
        (PlannedAction::Publish, None) => {
            return Err(Error::InvalidFields(vec![("number", "required")]));
        }
        (PlannedAction::Publish, number) => number,
        (PlannedAction::Unpublish, _) => None,
    };
    let mut db = access.db_to_change().await?;
    let head = entries::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if head.deleted {
        return Err(publishing::deleted());
    }
    let environment = open_environment(&mut db, input.environment).await?;
    if let Some(number) = number {
        let types = Types::of(&mut db, environment, input.environment).await?;
        let new = Publication {
            environment,
            kind: input.environment,
            entry: id,
            language: &input.language,
            wanted: Wanted::Newest(number),
            user: access.user(),
        };
        let ready = publishing::check(&mut db, head.type_id, &types, &new).await?;
        if !ready.main
            && !publishing::has_main(&mut db, environment, id).await?
            && !plans::main_comes_first(&mut db, environment, id, input.at).await?
        {
            return Err(publishing::main_first());
        }
    } else if types::is_main(&mut db, &input.language).await?.is_none() {
        return Err(Error::InvalidFields(vec![("language", "unknown")]));
    }
    let new = New {
        entry: id,
        language: &input.language,
        environment,
        action: input.action,
        number,
        at: input.at,
        by: access.user(),
    };
    let plan = plans::add(&mut db, new).await?;
    let project = db.project;
    let task = Task::RunPlan { project, plan };
    outbox::add_task(&mut db, task, Some(input.at)).await?;
    access
        .record(&mut db, Action::ChangePlanned, ("entry", id.0))
        .await?;
    let entry = whole(&mut db, id, access.user()).await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

/// What is planned in the whole project, the next first.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/plans", tag = "Reviews and plans", params(("project" = String, Path)), responses(
    (status = 200, body = Plans),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list_plans(access: ProjectAccess) -> Result<Json<Plans>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let plans = plans::list(&mut db, None, 200).await?;
    Ok(Json(Plans { plans }))
}

/// Cancel a plan, or remove one that failed.
///
/// Needs `content.publish`, and for production also `content.publish_production`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/plans/{plan_id}", tag = "Reviews and plans", params(("project" = String, Path), ("plan_id" = PlanId, Path)), responses(
    (status = 204, description = "Cancelled"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Unknown, cancelled, or done already"),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn cancel_plan(access: ProjectAccess, Id(id): Id<PlanId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::ContentPublish).await?;
    // Asked before the change, because a plan never moves to another environment.
    if let Some(kind) = plans::environment(&mut access.db().await?, id).await? {
        access.may_publish(kind).await?;
    }
    let mut db = access.db_to_change().await?;
    let entry = plans::cancel(&mut db, id).await?.ok_or(Error::NotFound)?;
    access
        .record(&mut db, Action::PlanCancelled, ("entry", entry.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
