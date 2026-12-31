//! The worker's part of a job. Each step is a transaction of its own and can run twice without harm.

use serde_json::Value;
use sqlx::PgPool;
use uuid::Uuid;

use super::{
    dto::{JobKind, JobState},
    store::{self, Job, Step},
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        content::{
            changes,
            convert::{Held, held},
            drafts::{self, Written},
            dto::{ContentType, Field, TypeKind},
            entries,
            handlers::{self, Draft},
            releases::store::hold_environment,
            shape::Schema,
            types,
            values::{IndexState, Refill, Rule},
        },
        projects::{
            self,
            access::{ProjectDb, still_may_publish_types, still_open},
            ids::{EntryId, ProjectId, TypeId},
        },
        webhooks::dto::Event,
    },
};

/// Languages of entries, in one transaction. Higher than the most languages of a project.
const CHUNK: usize = 50;
/// After these the job goes to the end of the queue, so that other projects get their turn (ASVS 15.2.2).
const CHUNKS: usize = 10;
/// Then it says that it failed, and somebody can start it again.
const MOST_TRIES: i32 = 5;

enum Went {
    On,
    Over,
    /// Something that the job relies on is no longer so.
    Stopped(&'static str),
    Failed(&'static str),
}

pub async fn run(
    database: &PgPool,
    project: ProjectId,
    of: TypeId,
    tries: i32,
) -> Result<(), Error> {
    for _ in 0..CHUNKS {
        match step(database, project, of).await {
            Ok(true) => {}
            Ok(false) => return Ok(()),
            Err(error @ (Error::Internal | Error::Unavailable)) if tries < MOST_TRIES => {
                return Err(error);
            }
            Err(error) => {
                let mut db = ProjectDb::open(database, project).await?;
                let Some(job) = store::next(&mut db, of).await? else {
                    return Ok(());
                };
                let problem = Some(error.parts().1);
                store::end(&mut db, job.id, JobState::Failed, problem, None).await?;
                db.commit().await?;
            }
        }
    }
    let mut db = ProjectDb::open(database, project).await?;
    store::wake(&mut db, of).await?;
    db.commit().await
}

/// Returns false when no job of the type is left.
async fn step(database: &PgPool, project: ProjectId, of: TypeId) -> Result<bool, Error> {
    let mut db = ProjectDb::open(database, project).await?;
    // The strong lock has to be the first one, so the job is looked at before it is held.
    let alone = store::next_is_alone(&mut db, of).await?;
    let held = if alone {
        projects::store::hold_alone(&mut db).await?
    } else {
        projects::store::hold(&mut db).await?
    };
    let Some(job) = store::next(&mut db, of).await? else {
        return Ok(false);
    };
    let went = match (job.kind, held) {
        (_, None) => Went::Stopped("project_deleted"),
        (JobKind::Fill | JobKind::Filter | JobKind::Unique, held) => match still_open(held) {
            Ok(()) if job.kind == JobKind::Fill => fill(&mut db, &job, of).await?,
            Ok(()) => index(&mut db, &job, of, alone).await?,
            Err(error) => Went::Stopped(error.parts().1),
        },
        // Nobody can lose the right to this one, and an archived project has websites too.
        (JobKind::Clean, _) => clean(&mut db, &job, of).await?,
    };
    match went {
        Went::On => {}
        Went::Over => store::end(&mut db, job.id, JobState::Finished, None, None).await?,
        Went::Stopped(why) => {
            store::end(&mut db, job.id, JobState::Stopped, Some(why), None).await?;
        }
        Went::Failed(why) => {
            store::end(&mut db, job.id, JobState::Failed, Some(why), None).await?;
        }
    }
    db.commit().await?;
    Ok(true)
}

/// What a filling job writes, and where.
struct Filling<'a> {
    schema: &'a Schema,
    of: &'a ContentType,
    field: &'a Field,
    value: &'a Value,
    by: UserId,
}

async fn fill(db: &mut ProjectDb, job: &Job, of: TypeId) -> Result<Went, Error> {
    // ASVS 8.3.2: asked again at each step, because hours can pass.
    if !still_may_publish_types(db, job.started_by).await? {
        return Ok(Went::Stopped("permission_denied"));
    }
    let schema = types::schema(db).await?;
    let of = schema.by_id(of).ok_or(Error::NotFound)?;
    let field = of
        .fields
        .iter()
        .find(|field| Some(field.id) == job.field_id);
    let field = field.filter(|field| field.active() && of.version == job.version);
    let value = field.and_then(|field| field.settings.default.as_ref());
    let (Some(field), Some(value)) = (field, value) else {
        return Ok(Went::Stopped("newer_version"));
    };
    if job.state == JobState::Waiting {
        let slots: Vec<String> = field.slots().map(str::to_owned).collect();
        let total = store::empty(db, of.id, &slots, field.localized).await?;
        store::begin(db, job.id, total).await?;
    }
    let after = job.after_entry.zip(job.after_language.clone());
    let count = i64::try_from(CHUNK).unwrap_or(i64::MAX);
    let mut rows = drafts::written(db, &[of.id.0], after.as_ref(), count).await?;
    let more = rows.len() == CHUNK;
    if more {
        // The rest of its languages can be in the next step, and it counts once.
        let last = rows.last().map(|one| one.entry_id);
        rows.retain(|one| Some(one.entry_id) != last);
    }
    let filling = Filling {
        schema: &schema,
        of,
        field,
        value,
        by: job.started_by,
    };
    let mut step = Step::default();
    for entry in rows.chunk_by(|one, next| one.entry_id == next.entry_id) {
        let (mut filled, mut refused) = (false, false);
        for one in entry.iter().filter(|one| one.main || field.localized) {
            match filling.fill(db, one).await? {
                Some(true) => filled = true,
                Some(false) => refused = true,
                None => {}
            }
        }
        step.skipped += i32::from(refused);
        step.done += i32::from(filled && !refused);
    }
    if let Some(last) = rows.last() {
        store::progress(db, job.id, &step, (last.entry_id, &last.language)).await?;
    }
    Ok(if more { Went::On } else { Went::Over })
}

impl Filling<'_> {
    /// `None` when it has a value, `false` when the entry cannot be saved.
    async fn fill(&self, db: &mut ProjectDb, one: &Written) -> Result<Option<bool>, Error> {
        let empty =
            |values: &serde_json::Map<_, _>| matches!(held(self.field, values), Held::Nothing);
        if !empty(one.document.by_slot()) {
            return Ok(None);
        }
        let entry = EntryId(one.entry_id);
        let head = entries::hold(db, entry).await?;
        // Somebody can have saved or deleted it since it was read.
        let newest = entries::document(db, entry, &one.language, None).await?;
        let Some((number, document)) = newest.filter(|(_, newest)| empty(newest.by_slot())) else {
            return Ok(None);
        };
        if head.is_none_or(|head| head.deleted) {
            return Ok(None);
        }
        let mut document = document.read(self.schema, self.of);
        document.insert(self.field.key.clone(), self.value.clone());
        let draft = Draft {
            entry,
            language: &one.language,
            main: one.main,
            number,
            document: &document,
        };
        sqlx::query("savepoint one").execute(&mut **db).await?;
        let saved = handlers::save(db, self.by, self.of, self.schema, draft, Event::EntrySaved);
        match saved.await {
            Ok(()) => {
                sqlx::query("release savepoint one")
                    .execute(&mut **db)
                    .await?;
                Ok(Some(true))
            }
            Err(Error::InvalidContent(_)) => {
                sqlx::query("rollback to savepoint one")
                    .execute(&mut **db)
                    .await?;
                Ok(Some(false))
            }
            Err(error) => Err(error),
        }
    }
}

/// Prepares a field so that it can be found by its values, and then turns its rule on.
async fn index(db: &mut ProjectDb, job: &Job, of: TypeId, alone: bool) -> Result<Went, Error> {
    if !still_may_publish_types(db, job.started_by).await? {
        return Ok(Went::Stopped("permission_denied"));
    }
    let environment = job.environment_id.ok_or(Error::Internal)?;
    let field = job.field_id.ok_or(Error::Internal)?;
    let Some(kind) = store::environment_kind(db, environment).await? else {
        return Ok(Went::Over);
    };
    let schema = types::schema_in(db, environment, kind).await?;
    let of = schema.by_id(of).filter(|of| of.version == job.version);
    let Some(of) = of else {
        return Ok(Went::Stopped("newer_version"));
    };
    let refill = Refill {
        of,
        field,
        environment,
        kind,
    };
    let rule = if job.kind == JobKind::Unique {
        Rule::Unique
    } else {
        Rule::Filter
    };
    if job.state == JobState::Waiting {
        refill.mark(db, rule, IndexState::Pending).await?;
        let total = refill.count(db).await?;
        store::begin(db, job.id, total).await?;
    }
    if job.read_all {
        // Another worker can have come this far since this step looked, and then it does not hold the project alone.
        return if alone {
            start_rule(db, job, &refill).await
        } else {
            Ok(Went::On)
        };
    }
    let count = i64::try_from(CHUNK).unwrap_or(i64::MAX);
    let entries = refill.entries(db, job.after_entry, count).await?;
    refill.write(db, &entries).await?;
    if let Some(last) = entries.last() {
        let step = Step {
            done: i32::try_from(entries.len()).unwrap_or(i32::MAX),
            skipped: 0,
        };
        store::progress(db, job.id, &step, (*last, "")).await?;
    }
    if entries.len() == CHUNK {
        return Ok(Went::On);
    }
    if rule == Rule::Unique {
        store::read_all(db, job.id).await?;
        return Ok(Went::On);
    }
    refill.mark(db, rule, IndexState::Ready).await?;
    Ok(Went::Over)
}

/// Nobody saves or publishes meanwhile, so an entry cannot slip in between looking and turning the rule on (ASVS 15.4.2).
async fn start_rule(db: &mut ProjectDb, job: &Job, refill: &Refill<'_>) -> Result<Went, Error> {
    let doubles = refill.doubles(db).await?;
    if doubles.is_empty() {
        refill.take(db).await?;
        refill.mark(db, Rule::Unique, IndexState::Ready).await?;
        return Ok(Went::Over);
    }
    store::found(db, job.id, &doubles).await?;
    refill.mark(db, Rule::Unique, IndexState::Failed).await?;
    Ok(Went::Failed("same_values"))
}

/// Every answer leaves private values out already. This takes them out of the copies themselves.
async fn clean(db: &mut ProjectDb, job: &Job, of: TypeId) -> Result<Went, Error> {
    let environment = job.environment_id.ok_or(Error::Internal)?;
    hold_environment(db, environment).await?;
    let Some(kind) = store::environment_kind(db, environment).await? else {
        return Ok(Went::Over);
    };
    let schema = types::schema_in(db, environment, kind).await?;
    let Some(of) = schema.by_id(of) else {
        return Ok(Went::Over);
    };
    let holders = changes::holders(&schema, &of.key).into_iter();
    let types: Vec<Uuid> = holders
        .filter(|of| of.kind != TypeKind::Component)
        .map(|of| of.id.0)
        .collect();
    if job.state == JobState::Waiting {
        let total = store::published(db, environment, &types).await?;
        store::begin(db, job.id, total).await?;
    }
    let after = job.after_entry.zip(job.after_language.as_deref());
    let count = i64::try_from(CHUNK).unwrap_or(i64::MAX);
    let mut copies = store::copies(db, environment, &types, after, count).await?;
    let more = copies.len() == CHUNK;
    if more {
        let last = copies.last().map(|one| one.entry_id);
        copies.retain(|one| Some(one.entry_id) != last);
    }
    for copy in &mut copies {
        let of = schema.by_id(copy.type_id).ok_or(Error::Internal)?;
        if copy.document.0.take_private(&schema, of) {
            store::replace_copy(db, environment, copy).await?;
        }
    }
    let entries = copies.chunk_by(|one, next| one.entry_id == next.entry_id);
    let step = Step {
        done: i32::try_from(entries.count()).unwrap_or(i32::MAX),
        skipped: 0,
    };
    if let Some(last) = copies.last() {
        store::progress(db, job.id, &step, (last.entry_id, &last.language)).await?;
    }
    Ok(if more { Went::On } else { Went::Over })
}
