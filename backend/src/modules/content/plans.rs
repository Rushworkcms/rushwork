//! Publishing and taking offline at a time that somebody chose.

use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use std::sync::Arc;
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{
    entries,
    publishing::{self, Publication, Types, Wanted},
};
use crate::{
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::domain::ids::UserId,
        media::moves,
        projects::{
            self,
            access::{ProjectDb, still_may_publish, still_open},
            ids::{EntryId, EnvironmentId, PlanId, ProjectId},
            service::tell_whoever,
        },
        websites::{dto::EnvironmentKind, handlers::open_environment},
    },
    storage::Storage,
    workers::outbox::ProjectNews,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum PlannedAction {
    Publish,
    Unpublish,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Plan {
    pub id: PlanId,
    pub entry: EntryId,
    /// The title of the entry in the main language.
    pub title: Option<String>,
    pub action: PlannedAction,
    pub environment: EnvironmentKind,
    #[schema(example = "en")]
    pub language: String,
    /// The version that will be published. Later versions do not change it.
    pub number: Option<i32>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    pub planned_by: Option<String>,
    /// The code of the error that stopped it, when its time came.
    #[schema(example = "review_needed")]
    pub failed: Option<String>,
}

pub async fn list(
    db: &mut ProjectDb,
    entry: Option<EntryId>,
    most: i64,
) -> Result<Vec<Plan>, Error> {
    let plans = sqlx::query_as(
        "select c.id, c.entry_id as entry, m.title, c.action, e.kind as environment, c.language, c.number, c.run_at as at,
                a.name as planned_by, c.failed
         from planned_changes c join environments e on e.project_id = c.project_id and e.id = c.environment_id
         left join languages g on g.project_id = c.project_id and g.main
         left join entry_languages m on m.project_id = c.project_id and m.entry_id = c.entry_id and m.language = g.code
         left join actors a on a.id = c.planned_by
         where c.project_id = $1 and ($2::uuid is null or c.entry_id = $2) order by c.run_at, c.id limit $3",
    );
    Ok(plans
        .bind(db.project)
        .bind(entry)
        .bind(most)
        .fetch_all(&mut **db)
        .await?)
}

pub struct New<'a> {
    pub entry: EntryId,
    pub language: &'a str,
    pub environment: EnvironmentId,
    pub action: PlannedAction,
    pub number: Option<i32>,
    pub at: OffsetDateTime,
    pub by: UserId,
}

/// A plan for the same change takes the place of an older one.
pub async fn add(db: &mut ProjectDb, new: New<'_>) -> Result<PlanId, Error> {
    let id = PlanId::new();
    sqlx::query(
        "delete from planned_changes where project_id = $1 and entry_id = $2 and language = $3 and environment_id = $4 and action = $5",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .bind(new.environment)
    .bind(new.action)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "insert into planned_changes (project_id, id, entry_id, language, environment_id, action, number, run_at, planned_by)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(db.project)
    .bind(id)
    .bind(new.entry)
    .bind(new.language)
    .bind(new.environment)
    .bind(new.action)
    .bind(new.number)
    .bind(new.at)
    .bind(new.by)
    .execute(&mut **db)
    .await?;
    Ok(id)
}

/// Whether the main language is planned to be there by then.
pub async fn main_comes_first(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entry: EntryId,
    at: OffsetDateTime,
) -> Result<bool, Error> {
    let planned = sqlx::query_scalar(
        "select exists (select 1 from planned_changes c join languages g on g.project_id = c.project_id and g.code = c.language and g.main
         join environments e on e.project_id = c.project_id and e.id = c.environment_id
         where c.project_id = $1 and c.entry_id = $3 and c.action = 'publish' and c.failed is null and c.run_at < $4
         and (c.environment_id = $2 or e.kind = 'production'))",
    );
    Ok(planned
        .bind(db.project)
        .bind(environment)
        .bind(entry)
        .bind(at)
        .fetch_one(&mut **db)
        .await?)
}

/// Where a plan would change something. `None` when it is cancelled or done.
pub async fn environment(db: &mut ProjectDb, id: PlanId) -> Result<Option<EnvironmentKind>, Error> {
    let kind = sqlx::query_scalar(
        "select e.kind from planned_changes c join environments e on e.project_id = c.project_id and e.id = c.environment_id
         where c.project_id = $1 and c.id = $2",
    );
    Ok(kind
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Returns the entry it was about.
pub async fn cancel(db: &mut ProjectDb, id: PlanId) -> Result<Option<EntryId>, Error> {
    let entry = sqlx::query_scalar(
        "delete from planned_changes where project_id = $1 and id = $2 returning entry_id",
    );
    Ok(entry
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// For an entry that is deleted.
pub async fn cancel_all(db: &mut ProjectDb, entry: EntryId) -> Result<(), Error> {
    sqlx::query("delete from planned_changes where project_id = $1 and entry_id = $2")
        .bind(db.project)
        .bind(entry)
        .execute(&mut **db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct Due {
    entry_id: EntryId,
    language: String,
    kind: EnvironmentKind,
    action: PlannedAction,
    number: Option<i32>,
    planned_by: UserId,
}

/// `None` when it was cancelled, replaced, done, or failed before.
async fn due(db: &mut ProjectDb, id: PlanId) -> Result<Option<Due>, Error> {
    let due = sqlx::query_as(
        "select c.entry_id, c.language, e.kind, c.action, c.number, c.planned_by
         from planned_changes c join environments e on e.project_id = c.project_id and e.id = c.environment_id
         where c.project_id = $1 and c.id = $2 and c.failed is null and c.run_at <= now()",
    );
    Ok(due
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// The worker's part. Everything is asked again, because weeks can lie between the plan and its time.
pub async fn run(
    database: &PgPool,
    storage: Option<&Arc<Storage>>,
    project: ProjectId,
    id: PlanId,
) -> Result<(), Error> {
    let patience = moves::FOR_THE_WORKER;
    moves::with_copies(database, storage, project, patience, || {
        attempt(database, project, id)
    })
    .await
}

async fn attempt(database: &PgPool, project: ProjectId, id: PlanId) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let Some(plan) = due(&mut db, id).await? else {
        return Ok(());
    };
    // Held in the order of every other change. Then it is read again, because it can be cancelled while this waited.
    let held = projects::store::hold(&mut db).await?;
    entries::hold(&mut db, plan.entry_id).await?;
    if due(&mut db, id).await?.is_none() {
        return Ok(());
    }
    match perform(&mut db, held, &plan).await {
        Ok(()) => {
            cancel(&mut db, id).await?;
            db.commit().await
        }
        Err(error @ (Error::Internal | Error::Unavailable | Error::NeedsMove(_))) => Err(error),
        Err(error) => {
            // What was done halfway goes away with its transaction.
            drop(db);
            let mut db = ProjectDb::open(database, project).await?;
            fail(&mut db, id, &plan, error.parts().1).await?;
            db.commit().await
        }
    }
}

async fn perform(
    db: &mut ProjectDb,
    project: Option<projects::store::Project>,
    plan: &Due,
) -> Result<(), Error> {
    still_open(project)?;
    if !still_may_publish(db, plan.planned_by, plan.kind).await? {
        return Err(Error::PermissionDenied);
    }
    let environment = open_environment(db, plan.kind).await?;
    let head = entries::hold(db, plan.entry_id)
        .await?
        .ok_or(Error::NotFound)?;
    let types = Types::of(db, environment, plan.kind).await?;
    let client = Client::at_its_time();
    let (action, changed) = match plan.action {
        PlannedAction::Publish => {
            let new = Publication {
                environment,
                kind: plan.kind,
                entry: plan.entry_id,
                language: &plan.language,
                wanted: Wanted::Exactly(plan.number.ok_or(Error::Internal)?),
                user: plan.planned_by,
            };
            publishing::publish(db, head.type_id, &types, new).await?;
            (Action::EntryPublished, true)
        }
        PlannedAction::Unpublish => {
            let of = types.newest.by_id(head.type_id).ok_or(Error::Internal)?;
            let place = (environment, plan.kind);
            let gone = publishing::unpublish(db, of, place, plan.entry_id, &plan.language).await?;
            (Action::EntryUnpublished, gone)
        }
    };
    if changed {
        let target = ("entry", plan.entry_id.0);
        audit::record_in(db, &client, action, Some(plan.planned_by), target).await?;
    }
    Ok(())
}

/// It stays in the list with the reason until somebody removes it or makes a new one.
async fn fail(db: &mut ProjectDb, id: PlanId, plan: &Due, code: &str) -> Result<(), Error> {
    sqlx::query("update planned_changes set failed = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(code)
        .execute(&mut **db)
        .await?;
    let target = ("entry", plan.entry_id.0);
    let client = Client::at_its_time();
    audit::record_in(db, &client, Action::PlanFailed, None, target).await?;
    // A closed project sends no letters about its content.
    if !projects::store::sends_letters(db).await? {
        return Ok(());
    }
    tell_whoever(db, Some(plan.planned_by), ProjectNews::PlanFailed).await
}
