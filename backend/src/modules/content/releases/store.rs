use std::collections::{BTreeMap, BTreeSet};

use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::dto::{
    MOST_ENTRIES, MovedEntry, MovedLanguage, Moving, ReleaseProblem, ReleaseRow, ReleaseState,
    Side, Work,
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        content::{
            dto::ContentType,
            stored::{Stored, TypeCopy},
        },
        projects::{
            access::ProjectDb,
            ids::{EntryId, EnvironmentId, ReleaseId},
        },
        websites::dto::EnvironmentKind,
    },
};

/// What the websites of $3 get: the newest copy, its own or that of production. The same rule as in the delivery module.
macro_rules! shown_there {
    () => {
        "select distinct on (p.entry_id, p.language) p.entry_id, p.language, p.number, p.left_out
         from published_documents p join environments v on v.project_id = p.project_id and v.id = p.environment_id
         where p.project_id = $1 and (v.id = $3 or v.kind = 'production')
         order by p.entry_id, p.language, p.published_at desc, p.environment_id desc"
    };
}

#[derive(sqlx::FromRow)]
pub struct Row {
    pub id: EntryId,
    pub title: Option<String>,
    pub r#type: String,
    pub is_new: bool,
    pub languages: Json<Vec<MovedLanguage>>,
    pub published_at: OffsetDateTime,
}

/// Entries that are published in one environment and that websites of the other do not get like that.
/// The last value cuts the list: one more than fits, so the caller sees that there are more.
pub async fn differences(db: &mut ProjectDb, from: Side, to: Side) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(concat!(
        "with there as (",
        shown_there!(),
        "), found as (
             select s.entry_id, s.type_id, max(s.published_at) as published_at, bool_and(t.entry_id is null) as is_new,
                    jsonb_agg(jsonb_build_object('language', s.language, 'number', s.number, 'before', t.number) order by s.language) as languages
             from published_documents s left join there t on t.entry_id = s.entry_id and t.language = s.language
             where s.project_id = $1 and s.environment_id = $2 group by s.entry_id, s.type_id
             having bool_or(t.entry_id is null or t.number <> s.number or t.left_out)
             order by 3 desc, 1 desc limit $4
         )
         select f.entry_id as id, l.title, c.key as type, f.is_new, f.languages, f.published_at
         from found f join content_types c on c.project_id = $1 and c.id = f.type_id
         left join languages g on g.project_id = $1 and g.main
         left join entry_languages l on l.project_id = $1 and l.entry_id = f.entry_id and l.language = g.code
         order by f.published_at desc, f.entry_id desc"
    ));
    Ok(rows
        .bind(db.project)
        .bind(from.id)
        .bind(to.id)
        .bind(i64::try_from(MOST_ENTRIES + 1).unwrap_or(i64::MAX))
        .fetch_all(&mut **db)
        .await?)
}

/// How many entries are the same in both, and how many only the second environment has.
pub async fn others(db: &mut ProjectDb, from: Side, to: Side) -> Result<(i64, i64), Error> {
    let counts = sqlx::query_as(concat!(
        "with there as (",
        shown_there!(),
        ") select (select count(*) from (
                 select 1 from published_documents s left join there t on t.entry_id = s.entry_id and t.language = s.language
                 where s.project_id = $1 and s.environment_id = $2 group by s.entry_id
                 having not bool_or(t.entry_id is null or t.number <> s.number or t.left_out)
             ) same),
             (select count(distinct o.entry_id) from published_documents o where o.project_id = $1 and o.environment_id = $3
                 and not exists (select 1 from published_documents s where s.project_id = $1 and s.environment_id = $2 and s.entry_id = o.entry_id))"
    ));
    Ok(counts
        .bind(db.project)
        .bind(from.id)
        .bind(to.id)
        .fetch_one(&mut **db)
        .await?)
}

/// The versions that are published in one environment, beside what websites of the other get now.
pub async fn moving(
    db: &mut ProjectDb,
    from: Side,
    to: Side,
    entries: &[EntryId],
) -> Result<Vec<Moving>, Error> {
    let ids: Vec<Uuid> = entries.iter().map(|id| id.0).collect();
    let rows = sqlx::query_as(concat!(
        "with there as (",
        shown_there!(),
        ") select s.entry_id as entry, s.language, s.number, t.number as before, s.type_id, s.published_at
         from published_documents s left join there t on t.entry_id = s.entry_id and t.language = s.language
         where s.project_id = $1 and s.environment_id = $2 and s.entry_id = any($4)
         order by s.entry_id, s.language"
    ));
    Ok(rows
        .bind(db.project)
        .bind(from.id)
        .bind(to.id)
        .bind(ids)
        .fetch_all(&mut **db)
        .await?)
}

/// By entry and language. One that was erased meanwhile is missing.
pub async fn documents(
    db: &mut ProjectDb,
    moving: &[Moving],
) -> Result<BTreeMap<(Uuid, String), Stored>, Error> {
    let rows: Vec<(Uuid, String, Json<Stored>)> = sqlx::query_as(
        "select v.entry_id, v.language, v.document from unnest($2::uuid[], $3::text[], $4::integer[]) w (entry, language, number)
         join entry_versions v on v.project_id = $1 and v.entry_id = w.entry and v.language = w.language and v.number = w.number",
    )
    .bind(db.project)
    .bind(moving.iter().map(|one| one.entry).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.language.as_str()).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.number).collect::<Vec<_>>())
    .fetch_all(&mut **db)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(entry, language, document)| ((entry, language), document.0))
        .collect())
}

/// Holds the entries, so that nobody saves, deletes or publishes them until the transaction ends.
/// Always in the same order, so that two releases do not wait for each other. Returns the deleted ones.
pub async fn hold(db: &mut ProjectDb, entries: &[Uuid]) -> Result<BTreeSet<Uuid>, Error> {
    let rows: Vec<(Uuid, bool)> = sqlx::query_as(
        "select id, deleted_at is not null from entries where project_id = $1 and id = any($2) order by id for no key update",
    )
    .bind(db.project)
    .bind(entries)
    .fetch_all(&mut **db)
    .await?;
    let deleted = rows.into_iter().filter(|(_, deleted)| *deleted);
    Ok(deleted.map(|(id, _)| id).collect())
}

/// Who approved which of these versions.
pub async fn approvals(
    db: &mut ProjectDb,
    moving: &[&Moving],
) -> Result<BTreeMap<(Uuid, String), String>, Error> {
    let rows: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
        "select r.entry_id, r.language, a.name from unnest($2::uuid[], $3::text[], $4::integer[]) w (entry, language, number)
         join reviews r on r.project_id = $1 and r.entry_id = w.entry and r.language = w.language and r.number = w.number
         join entries e on e.project_id = r.project_id and e.id = r.entry_id
         join content_types t on t.project_id = e.project_id and t.id = e.type_id
         left join actors a on a.id = r.decided_by where r.state = 'approved' and r.values_changed_in = t.values_changed_in",
    )
    .bind(db.project)
    .bind(moving.iter().map(|one| one.entry).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.language.as_str()).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.number).collect::<Vec<_>>())
    .fetch_all(&mut **db)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(entry, language, name)| ((entry, language), name.unwrap_or_default()))
        .collect())
}

/// Which of these entries websites there get, and in which languages.
pub async fn shown(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entries: &[Uuid],
) -> Result<BTreeSet<(Uuid, String)>, Error> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "select p.entry_id, p.language from published_documents p
         join environments v on v.project_id = p.project_id and v.id = p.environment_id
         where p.project_id = $1 and p.entry_id = any($3) and (v.id = $2 or v.kind = 'production')",
    )
    .bind(db.project)
    .bind(environment)
    .bind(entries)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().collect())
}

/// Which of these entries are published in exactly this environment, so that a release could bring them.
pub async fn published(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entries: &[Uuid],
) -> Result<BTreeSet<Uuid>, Error> {
    let rows: Vec<Uuid> = sqlx::query_scalar(
        "select distinct entry_id from published_documents where project_id = $1 and environment_id = $2 and entry_id = any($3)",
    )
    .bind(db.project)
    .bind(environment)
    .bind(entries)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().collect())
}

/// A page address: the type, the language, and the last part.
pub type Address = (Uuid, String, String);

/// Who has these addresses in the environment, by address.
pub async fn owners(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    addresses: &[&Address],
) -> Result<Vec<(Address, Uuid)>, Error> {
    let rows: Vec<(Uuid, String, String, Uuid)> = sqlx::query_as(
        "select p.type_id, p.language, p.slug, p.entry_id from unnest($3::uuid[], $4::text[], $5::text[]) w (type, language, slug)
         join published_documents p on p.project_id = $1 and p.environment_id = $2
              and p.type_id = w.type and p.language = w.language and p.slug = w.slug",
    )
    .bind(db.project)
    .bind(environment)
    .bind(addresses.iter().map(|one| one.0).collect::<Vec<_>>())
    .bind(addresses.iter().map(|one| one.1.as_str()).collect::<Vec<_>>())
    .bind(addresses.iter().map(|one| one.2.as_str()).collect::<Vec<_>>())
    .fetch_all(&mut **db)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(of, language, slug, entry)| ((of, language, slug), entry))
        .collect())
}

/// Takes the addresses of these entries away for a moment, so that two of them can swap theirs. Returns the old ones.
pub async fn free_addresses(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    moving: &[Moving],
) -> Result<BTreeMap<(Uuid, String), String>, Error> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "with old as (
             select p.entry_id, p.language, p.slug from unnest($3::uuid[], $4::text[]) w (entry, language)
             join published_documents p on p.project_id = $1 and p.environment_id = $2
                  and p.entry_id = w.entry and p.language = w.language and p.slug is not null
         ), freed as (
             update published_documents p set slug = null from old
             where p.project_id = $1 and p.environment_id = $2 and p.entry_id = old.entry_id and p.language = old.language
             returning p.entry_id
         )
         select entry_id, language, slug from old where (select count(*) from freed) >= 0",
    )
    .bind(db.project)
    .bind(environment)
    .bind(moving.iter().map(|one| one.entry).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.language.as_str()).collect::<Vec<_>>())
    .fetch_all(&mut **db)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(entry, language, slug)| ((entry, language), slug))
        .collect())
}

/// How many published entries have a value for this field.
pub async fn filled_in(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    of: &str,
    slots: &[String],
) -> Result<i64, Error> {
    let count = sqlx::query_scalar(
        "select count(distinct p.entry_id) from published_documents p join content_types t on t.project_id = p.project_id and t.id = p.type_id
         where p.project_id = $1 and p.environment_id = $2 and t.key = $3
           and exists (select 1 from unnest($4::text[]) slot where jsonb_typeof(p.document -> slot) <> 'null')",
    );
    Ok(count
        .bind(db.project)
        .bind(environment)
        .bind(of)
        .bind(slots)
        .fetch_one(&mut **db)
        .await?)
}

/// The caller holds the project alone, so the numbers have no gaps and no twins.
pub async fn add(
    db: &mut ProjectDb,
    id: ReleaseId,
    work: &Work,
    entries: usize,
    by: UserId,
) -> Result<(), Error> {
    let count = |many: usize| i32::try_from(many).map_err(|_| Error::Internal);
    sqlx::query(
        "insert into releases (project_id, id, number, from_id, to_id, types, entries, started_by)
         select $1, $2, coalesce(max(number), 0) + 1, $3, $4, $5, $6, $7 from releases where project_id = $1",
    )
    .bind(db.project)
    .bind(id)
    .bind(work.from.id)
    .bind(work.to.id)
    .bind(count(work.types.len())?)
    .bind(count(entries)?)
    .bind(by)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "insert into release_items (project_id, release_id, place, type_id, definition)
         select $1, $2, w.place, w.type, w.definition
         from unnest($3::uuid[], $4::jsonb[]) with ordinality w (type, definition, place)",
    )
    .bind(db.project)
    .bind(id)
    .bind(work.types.iter().map(|of| of.id.0).collect::<Vec<_>>())
    .bind(
        work.types
            .iter()
            .map(|of| Json(TypeCopy::from(of)))
            .collect::<Vec<_>>(),
    )
    .execute(&mut **db)
    .await?;
    let moving = &work.entries;
    sqlx::query(
        "insert into release_items (project_id, release_id, place, entry_id, language, number)
         select $1, $2, $3 + w.place, w.entry, w.language, w.number
         from unnest($4::uuid[], $5::text[], $6::integer[]) with ordinality w (entry, language, number, place)",
    )
    .bind(db.project)
    .bind(id)
    .bind(count(work.types.len())?)
    .bind(moving.iter().map(|one| one.entry).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.language.as_str()).collect::<Vec<_>>())
    .bind(moving.iter().map(|one| one.number).collect::<Vec<_>>())
    .execute(&mut **db)
    .await?;
    Ok(())
}

macro_rules! rows {
    ($rest:literal) => {
        concat!(
            "select r.id, r.number, f.kind as from, t.kind as to, r.state, r.types, r.entries, r.done,
                    a.name as started_by, r.started_at, r.finished_at
             from releases r join environments f on f.project_id = r.project_id and f.id = r.from_id
             join environments t on t.project_id = r.project_id and t.id = r.to_id
             left join actors a on a.id = r.started_by where r.project_id = $1 ",
            $rest
        )
    };
}

/// 50, and one more to see that there are more.
pub async fn list(db: &mut ProjectDb, before: Option<i32>) -> Result<Vec<ReleaseRow>, Error> {
    let rows = sqlx::query_as(rows!(
        "and ($2::integer is null or r.number < $2) order by r.number desc limit 51"
    ));
    Ok(rows
        .bind(db.project)
        .bind(before)
        .fetch_all(&mut **db)
        .await?)
}

pub async fn read(db: &mut ProjectDb, id: ReleaseId) -> Result<Option<ReleaseRow>, Error> {
    let row = sqlx::query_as(rows!("and r.id = $2"));
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn problems(db: &mut ProjectDb, id: ReleaseId) -> Result<Vec<ReleaseProblem>, Error> {
    let found: Json<Vec<ReleaseProblem>> =
        sqlx::query_scalar("select problems from releases where project_id = $1 and id = $2")
            .bind(db.project)
            .bind(id)
            .fetch_one(&mut **db)
            .await?;
    Ok(found.0)
}

/// The types as they were when the release was started.
pub async fn types(db: &mut ProjectDb, id: ReleaseId) -> Result<Vec<ContentType>, Error> {
    let types: Vec<Json<TypeCopy>> = sqlx::query_scalar(
        "select definition from release_items where project_id = $1 and release_id = $2 and type_id is not null order by place",
    )
    .bind(db.project)
    .bind(id)
    .fetch_all(&mut **db)
    .await?;
    Ok(types.into_iter().map(|of| of.0.into()).collect())
}

/// `before` is empty and `published_at` means nothing here. Only a summary shows them.
/// The main language of an entry comes first, because the others may share its address.
pub async fn items(db: &mut ProjectDb, id: ReleaseId) -> Result<Vec<Moving>, Error> {
    let rows = sqlx::query_as(
        "select i.entry_id as entry, i.language, i.number, null::integer as before, e.type_id, e.changed_at as published_at
         from release_items i join entries e on e.project_id = i.project_id and e.id = i.entry_id
         join languages g on g.project_id = i.project_id and g.code = i.language
         where i.project_id = $1 and i.release_id = $2 order by i.entry_id, g.main desc, i.language",
    );
    Ok(rows.bind(db.project).bind(id).fetch_all(&mut **db).await?)
}

pub async fn moved(db: &mut ProjectDb, id: ReleaseId) -> Result<Vec<MovedEntry>, Error> {
    let rows: Vec<(EntryId, Option<String>, String, String, i32)> = sqlx::query_as(
        "select i.entry_id, l.title, t.key, i.language, i.number from release_items i
         join entries e on e.project_id = i.project_id and e.id = i.entry_id
         join content_types t on t.project_id = e.project_id and t.id = e.type_id
         left join languages g on g.project_id = i.project_id and g.main
         left join entry_languages l on l.project_id = i.project_id and l.entry_id = i.entry_id and l.language = g.code
         where i.project_id = $1 and i.release_id = $2 order by lower(l.title), i.entry_id, i.language",
    )
    .bind(db.project)
    .bind(id)
    .fetch_all(&mut **db)
    .await?;
    let rows = rows
        .into_iter()
        .map(|(id, title, r#type, language, number)| MovedEntry {
            id,
            title,
            r#type,
            language,
            number,
        });
    Ok(rows.collect())
}

/// The names of entries in the main language.
pub async fn titles(db: &mut ProjectDb, entries: &[Uuid]) -> Result<BTreeMap<Uuid, String>, Error> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "select l.entry_id, l.title from entry_languages l join languages g on g.project_id = l.project_id and g.code = l.language and g.main
         where l.project_id = $1 and l.entry_id = any($2) and l.title is not null",
    )
    .bind(db.project)
    .bind(entries)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().collect())
}

/// What the worker needs of a release.
#[derive(sqlx::FromRow)]
pub struct Started {
    pub state: ReleaseState,
    pub from_kind: EnvironmentKind,
    pub to_kind: EnvironmentKind,
    pub to_id: EnvironmentId,
    pub types: i32,
    pub entries: i32,
    /// Empty when the account is gone.
    pub started_by: Option<UserId>,
}

pub async fn started(db: &mut ProjectDb, id: ReleaseId) -> Result<Option<Started>, Error> {
    let row = sqlx::query_as(
        "select r.state, f.kind as from_kind, t.kind as to_kind, r.to_id, r.types, r.entries, r.started_by
         from releases r join environments f on f.project_id = r.project_id and f.id = r.from_id
         join environments t on t.project_id = r.project_id and t.id = r.to_id
         where r.project_id = $1 and r.id = $2",
    );
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// One release at a time goes to an environment. The second one waits here, and then sees what the first one did.
pub async fn hold_environment(db: &mut ProjectDb, id: EnvironmentId) -> Result<(), Error> {
    sqlx::query("select 1 from environments where project_id = $1 and id = $2 for no key update")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// How far it is. A release that is over stays as it is.
pub async fn progress(db: &mut ProjectDb, id: ReleaseId, done: usize) -> Result<(), Error> {
    sqlx::query(
        "update releases set state = 'running', done = $3 where project_id = $1 and id = $2 and state in ('waiting', 'running')",
    )
    .bind(db.project)
    .bind(id)
    .bind(i32::try_from(done).unwrap_or(i32::MAX))
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Returns false when it was over before.
pub async fn end(
    db: &mut ProjectDb,
    id: ReleaseId,
    state: ReleaseState,
    problems: &[ReleaseProblem],
) -> Result<bool, Error> {
    let ended = sqlx::query(
        "update releases set state = $3, problems = $4, finished_at = now()
         where project_id = $1 and id = $2 and state in ('waiting', 'running')",
    )
    .bind(db.project)
    .bind(id)
    .bind(state)
    .bind(Json(problems))
    .execute(&mut **db)
    .await?;
    Ok(ended.rows_affected() == 1)
}
