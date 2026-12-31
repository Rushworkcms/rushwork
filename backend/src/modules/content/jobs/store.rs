//! Everything the database knows about jobs of types.

use sqlx::types::Json;
use uuid::Uuid;

use super::dto::{JobKind, JobState, SameEntry, TypeJob};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        content::{stored::Stored, values::Rule},
        projects::{
            access::ProjectDb,
            ids::{EnvironmentId, FieldId, JobId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
    workers::outbox::{self, Task},
};

pub struct NewJob {
    pub of: TypeId,
    pub version: i32,
    pub work: Work,
    pub by: UserId,
}

#[derive(Clone, Copy)]
pub enum Work {
    Fill(FieldId),
    Clean(EnvironmentId),
    Index(EnvironmentId, FieldId, Rule),
}

pub async fn add(db: &mut ProjectDb, new: NewJob) -> Result<JobId, Error> {
    let id = JobId::new();
    let (kind, field, environment) = match new.work {
        Work::Fill(field) => (JobKind::Fill, Some(field), None),
        Work::Clean(environment) => (JobKind::Clean, None, Some(environment)),
        Work::Index(environment, field, rule) => {
            let kind = match rule {
                Rule::Filter => JobKind::Filter,
                Rule::Unique => JobKind::Unique,
            };
            (kind, Some(field), Some(environment))
        }
    };
    sqlx::query(
        "insert into type_jobs (project_id, id, type_id, kind, field_id, environment_id, version, started_by)
         values ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(db.project)
    .bind(id)
    .bind(new.of)
    .bind(kind)
    .bind(field)
    .bind(environment)
    .bind(new.version)
    .bind(new.by)
    .execute(&mut **db)
    .await?;
    wake(db, new.of).await?;
    Ok(id)
}

/// Two of these for one type do no harm: each step takes the row of the job first.
pub async fn wake(db: &mut ProjectDb, of: TypeId) -> Result<(), Error> {
    let project = db.project;
    outbox::add_task(db, Task::RunTypeJob { project, of }, None).await
}

pub async fn list(db: &mut ProjectDb, of: TypeId) -> Result<Vec<TypeJob>, Error> {
    let jobs = sqlx::query_as(
        "select j.id, j.kind, j.version, j.field_id, e.kind as environment, j.state, j.total, j.done, j.skipped, j.problem,
                j.created_at, j.ended_at, a.name as stopped_by, j.found
         from type_jobs j
         left join environments e on e.project_id = j.project_id and e.id = j.environment_id
         left join actors a on a.id = j.stopped_by
         where j.project_id = $1 and j.type_id = $2 order by j.id desc limit 50",
    );
    Ok(jobs.bind(db.project).bind(of).fetch_all(&mut **db).await?)
}

/// Gives the jobs the names of the entries they found. The caller has asked whether this person may read content.
pub async fn name_found(db: &mut ProjectDb, jobs: &mut [TypeJob]) -> Result<(), Error> {
    let ids: Vec<Uuid> = jobs.iter().flat_map(|job| job.found.clone()).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let named: Vec<SameEntry> = sqlx::query_as(
        "select l.entry_id as id, l.title from entry_languages l
         join languages g on g.project_id = l.project_id and g.code = l.language and g.main
         where l.project_id = $1 and l.entry_id = any ($2)",
    )
    .bind(db.project)
    .bind(ids)
    .fetch_all(&mut **db)
    .await?;
    for job in jobs {
        let found = job.found.iter();
        let found = found.filter_map(|id| named.iter().find(|entry| entry.id.0 == *id));
        job.entries = found.cloned().collect();
    }
    Ok(())
}

/// What a step has to know.
#[derive(Clone, sqlx::FromRow)]
pub struct Job {
    pub id: JobId,
    pub kind: JobKind,
    pub field_id: Option<FieldId>,
    pub environment_id: Option<EnvironmentId>,
    pub version: i32,
    pub state: JobState,
    pub done: i32,
    pub after_entry: Option<Uuid>,
    pub after_language: Option<String>,
    pub started_by: UserId,
    /// Every entry was read, and only the rule itself is left to do.
    pub read_all: bool,
}

/// Whether the next step turns a rule on, so that it needs the project for itself.
pub async fn next_is_alone(db: &mut ProjectDb, of: TypeId) -> Result<bool, Error> {
    let alone: Option<bool> = sqlx::query_scalar(
        "select read_all from type_jobs where project_id = $1 and type_id = $2 and state in ('waiting', 'running') order by id limit 1",
    )
    .bind(db.project)
    .bind(of)
    .fetch_optional(&mut **db)
    .await?;
    Ok(alone.unwrap_or(false))
}

/// The one that a person asked for, held so that no step changes it meanwhile.
pub async fn hold(db: &mut ProjectDb, of: TypeId, id: JobId) -> Result<Option<Job>, Error> {
    let job = sqlx::query_as(
        "select id, kind, field_id, environment_id, version, state, done, after_entry, after_language, started_by, read_all
         from type_jobs where project_id = $1 and type_id = $2 and id = $3 for no key update",
    );
    Ok(job
        .bind(db.project)
        .bind(of)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// The oldest one that is not over.
pub async fn next(db: &mut ProjectDb, of: TypeId) -> Result<Option<Job>, Error> {
    let job = sqlx::query_as(
        "select id, kind, field_id, environment_id, version, state, done, after_entry, after_language, started_by, read_all
         from type_jobs where project_id = $1 and type_id = $2 and state in ('waiting', 'running')
         order by id limit 1 for no key update",
    );
    Ok(job
        .bind(db.project)
        .bind(of)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn begin(db: &mut ProjectDb, id: JobId, total: i64) -> Result<(), Error> {
    sqlx::query(
        "update type_jobs set state = 'running', done = case when kind in ('filter', 'unique') then 0 else done end,
                total = $3 + case when kind in ('filter', 'unique') then 0 else done end, skipped = 0, changed_at = now()
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(i32::try_from(total).unwrap_or(i32::MAX))
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Entries of one step.
#[derive(Default)]
pub struct Step {
    pub done: i32,
    pub skipped: i32,
}

pub async fn progress(
    db: &mut ProjectDb,
    id: JobId,
    step: &Step,
    (entry, language): (Uuid, &str),
) -> Result<(), Error> {
    sqlx::query(
        "update type_jobs set done = done + $3, skipped = skipped + $4, after_entry = $5, after_language = $6, changed_at = now()
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(step.done)
    .bind(step.skipped)
    .bind(entry)
    .bind(language)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn read_all(db: &mut ProjectDb, id: JobId) -> Result<(), Error> {
    sqlx::query("update type_jobs set read_all = true, changed_at = now() where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Entries that share a value, for the people who can change them.
pub async fn found(db: &mut ProjectDb, id: JobId, entries: &[Uuid]) -> Result<(), Error> {
    sqlx::query("update type_jobs set found = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(entries)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// A finished one says what it did, because entries can come and go while it runs.
pub async fn end(
    db: &mut ProjectDb,
    id: JobId,
    state: JobState,
    problem: Option<&str>,
    by: Option<UserId>,
) -> Result<(), Error> {
    sqlx::query(
        "update type_jobs set state = $3, problem = $4, stopped_by = $5, changed_at = now(), ended_at = now(),
                total = case when $3 = 'finished' then done + skipped else total end
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(state)
    .bind(problem)
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// From the first entry on, because what was finished is passed over.
pub async fn again(db: &mut ProjectDb, id: JobId, by: UserId) -> Result<(), Error> {
    sqlx::query(
        "update type_jobs set state = 'waiting', problem = null, stopped_by = null, started_by = $3, ended_at = null,
                after_entry = null, after_language = null, read_all = false, found = '{}', changed_at = now()
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Entries in which none of these slots has a value. `everywhere` asks each language, not only the main one.
pub async fn empty(
    db: &mut ProjectDb,
    of: TypeId,
    slots: &[String],
    everywhere: bool,
) -> Result<i64, Error> {
    let count = sqlx::query_scalar(
        "select count(distinct l.entry_id) from entry_languages l
         join entries e on e.project_id = l.project_id and e.id = l.entry_id and e.deleted_at is null
         join languages g on g.project_id = l.project_id and g.code = l.language
         join entry_versions v on v.project_id = l.project_id and v.entry_id = l.entry_id and v.language = l.language and v.number = l.number
         where l.project_id = $1 and l.type_id = $2 and (g.main or $4)
           and not exists (select from unnest($3::text[]) slot where jsonb_typeof(v.document -> slot) <> 'null')",
    );
    Ok(count
        .bind(db.project)
        .bind(of)
        .bind(slots)
        .bind(everywhere)
        .fetch_one(&mut **db)
        .await?)
}

/// `None` when it was removed.
pub async fn environment_kind(
    db: &mut ProjectDb,
    id: EnvironmentId,
) -> Result<Option<EnvironmentKind>, Error> {
    let kind =
        sqlx::query_scalar("select kind from environments where project_id = $1 and id = $2");
    Ok(kind
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn published(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    types: &[Uuid],
) -> Result<i64, Error> {
    let count = sqlx::query_scalar(
        "select count(distinct entry_id) from published_documents where project_id = $1 and environment_id = $2 and type_id = any ($3)",
    );
    Ok(count
        .bind(db.project)
        .bind(environment)
        .bind(types)
        .fetch_one(&mut **db)
        .await?)
}

#[derive(sqlx::FromRow)]
pub struct Copy {
    pub entry_id: Uuid,
    pub language: String,
    pub type_id: TypeId,
    pub document: Json<Stored>,
}

/// Copies after the last one that was read, held until the step is over.
pub async fn copies(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    types: &[Uuid],
    after: Option<(Uuid, &str)>,
    count: i64,
) -> Result<Vec<Copy>, Error> {
    let (entry, language) = after.unzip();
    let rows = sqlx::query_as(
        "select entry_id, language, type_id, document from published_documents
         where project_id = $1 and environment_id = $2 and type_id = any ($3)
           and ($4::uuid is null or (entry_id, language) > ($4, $5))
         order by entry_id, language limit $6 for no key update",
    );
    Ok(rows
        .bind(db.project)
        .bind(environment)
        .bind(types)
        .bind(entry)
        .bind(language)
        .bind(count)
        .fetch_all(&mut **db)
        .await?)
}

/// Files that nothing in the copy names any more go with it.
pub async fn replace_copy(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    copy: &Copy,
) -> Result<(), Error> {
    sqlx::query(
        "update published_documents set document = $5 where project_id = $1 and environment_id = $2 and entry_id = $3 and language = $4",
    )
    .bind(db.project)
    .bind(environment)
    .bind(copy.entry_id)
    .bind(&copy.language)
    .bind(&copy.document)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "delete from published_media where project_id = $1 and environment_id = $2 and entry_id = $3 and language = $4 and position(media_id::text in $5::jsonb::text) = 0",
    )
    .bind(db.project)
    .bind(environment)
    .bind(copy.entry_id)
    .bind(&copy.language)
    .bind(&copy.document)
    .execute(&mut **db)
    .await?;
    Ok(())
}
