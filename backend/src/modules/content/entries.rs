//! Everything the database knows about entries and their versions.

use std::collections::BTreeMap;

use serde_json::Value;
use sqlx::{PgPool, types::Json};
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    document::Reference,
    dto::{ContentType, EntriesQuery, EntryLanguage, EntryRow, Field, Version},
    shape::Shape,
    stored::Stored,
    values,
};
use crate::{
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EntryId, FieldId, MediaId, ProjectId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
};

pub const PER_PAGE: usize = 50;
const MOST_IDS: usize = 200;

/// One more than a page holds, to know whether others follow.
fn page() -> i64 {
    i64::try_from(PER_PAGE + 1).unwrap_or(i64::MAX)
}

/// Cuts the extra row off again.
pub fn cut<T>(mut rows: Vec<T>) -> (Vec<T>, bool) {
    let more = rows.len() > PER_PAGE;
    rows.truncate(PER_PAGE);
    (rows, more)
}

/// The state is a comparison with what the websites of one environment get: the newest copy, its own or that of production.
/// The same rule as `published!` in the delivery module.
macro_rules! rows {
    ($rest:literal) => {
        rows!("'production'", $rest)
    };
    ($environment:literal, $rest:literal) => {
        concat!(
            "select e.id, t.key as type, coalesce(m.title, (select l.title from entry_languages l
                    where l.project_id = e.project_id and l.entry_id = e.id and l.title is not null order by l.language limit 1)) as title,
                    array(select l.language from entry_languages l where l.project_id = e.project_id and l.entry_id = e.id order by l.language) as languages,
                    s.state,
                    exists (select 1 from reviews r join entry_languages l on l.project_id = r.project_id and l.entry_id = r.entry_id
                            and l.language = r.language and l.number = r.number
                            where r.project_id = e.project_id and r.entry_id = e.id and r.state = 'asked') as review_asked,
                    e.changed_at, u.name as changed_by, e.deleted_at, e.erase_at
             from entries e
             join content_types t on t.project_id = e.project_id and t.id = e.type_id
             left join languages g on g.project_id = e.project_id and g.main
             left join entry_languages m on m.project_id = e.project_id and m.entry_id = e.id and m.language = g.code
             left join actors u on u.id = e.changed_by
             cross join lateral (select case
                 when not exists (select 1 from published_documents p join environments v on v.project_id = p.project_id and v.id = p.environment_id
                                  where p.project_id = e.project_id and p.entry_id = e.id and v.kind in (",
            $environment,
            ", 'production')) then 'draft'
                 when exists (select 1 from entry_languages l where l.project_id = e.project_id and l.entry_id = e.id and l.number is distinct from (
                                  select case when not p.left_out then p.number end from published_documents p join environments v on v.project_id = p.project_id and v.id = p.environment_id
                                  where p.project_id = l.project_id and p.entry_id = l.entry_id and p.language = l.language
                                  and v.kind in (",
            $environment,
            ", 'production') order by p.published_at desc, p.environment_id desc limit 1)) then 'changed'
                 else 'live' end as state) s
             where e.project_id = $1 ",
            $rest
        )
    };
}

/// `None` when the page holds more, or an ID is none.
pub async fn list(db: &mut ProjectDb, query: &EntriesQuery) -> Result<Vec<EntryRow>, Error> {
    let words = |text: &Option<String>| {
        text.as_ref()
            .map(|text| text.split(',').map(str::to_owned).collect::<Vec<_>>())
    };
    let ids = match words(&query.ids) {
        None => None,
        Some(ids) if ids.len() > MOST_IDS => return Err(Error::BadRequest),
        Some(ids) => Some(
            ids.iter()
                .map(|id| id.parse())
                .collect::<Result<Vec<Uuid>, _>>()
                .map_err(|_| Error::BadRequest)?,
        ),
    };
    let most = if ids.is_some() { 200 } else { page() };
    // ponytail: the title search reads every entry of the types. Add a trigram index when a project has many thousands.
    let rows = sqlx::query_as(rows!(
        "$10",
        "and ($2::text[] is null or t.key = any($2))
         and ($3::text is null or exists (select 1 from entry_languages l where l.project_id = e.project_id
              and l.entry_id = e.id and strpos(lower(l.title), lower($3)) > 0))
         and ($4::uuid[] is null or e.id = any($4))
         and (e.deleted_at is not null) = $5
         and ($6::uuid is null or (e.changed_at, e.id) < (select b.changed_at, b.id from entries b where b.project_id = $1 and b.id = $6))
         and ($8::text is null or s.state = $8)
         and (not $9 or exists (select 1 from reviews r join entry_languages l on l.project_id = r.project_id and l.entry_id = r.entry_id
              and l.language = r.language and l.number = r.number
              where r.project_id = e.project_id and r.entry_id = e.id and r.state = 'asked'))
         order by e.changed_at desc, e.id desc limit $7"
    ));
    let search = query.q.as_deref().map(str::trim);
    Ok(rows
        .bind(db.project)
        .bind(words(&query.types))
        .bind(search.filter(|text| !text.is_empty()))
        .bind(ids)
        .bind(query.deleted)
        .bind(query.after)
        .bind(most)
        .bind(query.state)
        .bind(query.review_asked)
        .bind(query.environment.unwrap_or(EnvironmentKind::Production))
        .fetch_all(&mut **db)
        .await?)
}

pub async fn read(db: &mut ProjectDb, id: EntryId) -> Result<Option<EntryRow>, Error> {
    let row = sqlx::query_as(rows!("and e.id = $2"));
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Entries whose newest version points to this one.
pub async fn uses(db: &mut ProjectDb, id: EntryId) -> Result<Vec<EntryRow>, Error> {
    let rows = sqlx::query_as(rows!(
        "and e.deleted_at is null and e.id <> $2 and exists (select 1 from entry_references r
             where r.project_id = e.project_id and r.entry_id = e.id and r.target_id = $2)
         order by e.changed_at desc, e.id desc limit $3"
    ));
    Ok(rows
        .bind(db.project)
        .bind(id)
        .bind(page())
        .fetch_all(&mut **db)
        .await?)
}

pub async fn of_ids(db: &mut ProjectDb, ids: &[Uuid]) -> Result<Vec<EntryRow>, Error> {
    let rows = sqlx::query_as(rows!(
        "and e.id = any($2) order by e.changed_at desc, e.id desc limit $3"
    ));
    Ok(rows
        .bind(db.project)
        .bind(ids)
        .bind(page())
        .fetch_all(&mut **db)
        .await?)
}

/// Entries that show this file in their newest version or on a website.
pub async fn uses_of_media(db: &mut ProjectDb, id: MediaId) -> Result<Vec<EntryRow>, Error> {
    let rows = sqlx::query_as(rows!(
        "and e.deleted_at is null and (exists (select 1 from entry_media r
             where r.project_id = e.project_id and r.entry_id = e.id and r.media_id = $2)
             or exists (select 1 from published_media r
             where r.project_id = e.project_id and r.entry_id = e.id and r.media_id = $2))
         order by e.changed_at desc, e.id desc limit $3"
    ));
    Ok(rows
        .bind(db.project)
        .bind(id)
        .bind(page())
        .fetch_all(&mut **db)
        .await?)
}

/// `yours` is about the person who asks.
pub async fn languages(
    db: &mut ProjectDb,
    id: EntryId,
    who: UserId,
) -> Result<Vec<EntryLanguage>, Error> {
    let rows = sqlx::query_as(
        "select l.language, l.number, l.title, l.changed_at, u.name as changed_by,
                coalesce(l.changed_by = $3 or a.created_by = $3, false) as yours
         from entry_languages l left join actors u on u.id = l.changed_by
         left join apps a on a.project_id = l.project_id and a.id = l.changed_by
         where l.project_id = $1 and l.entry_id = $2 order by l.language",
    );
    Ok(rows
        .bind(db.project)
        .bind(id)
        .bind(who)
        .fetch_all(&mut **db)
        .await?)
}

/// `shared` when the address of the main language counts for all.
pub async fn slug(
    db: &mut ProjectDb,
    id: EntryId,
    language: &str,
    shared: bool,
) -> Result<Option<String>, Error> {
    let slug = sqlx::query_scalar(
        "select l.slug from entry_languages l join languages g on g.project_id = l.project_id and g.code = l.language
         where l.project_id = $1 and l.entry_id = $2 and case when $4 then g.main else l.language = $3 end",
    );
    let found: Option<Option<String>> = slug
        .bind(db.project)
        .bind(id)
        .bind(language)
        .bind(shared)
        .fetch_optional(&mut **db)
        .await?;
    Ok(found.flatten())
}

#[derive(sqlx::FromRow)]
pub struct Head {
    pub type_id: TypeId,
    pub deleted: bool,
}

/// Holds the entry until the transaction ends, so two saves come one after the other.
/// Others can still link to it, or two entries that link to each other would block each other.
pub async fn hold(db: &mut ProjectDb, id: EntryId) -> Result<Option<Head>, Error> {
    let head = sqlx::query_as(
        "select type_id, deleted_at is not null as deleted from entries where project_id = $1 and id = $2 for no key update",
    );
    Ok(head
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Like `hold`, and nobody links to it meanwhile.
pub async fn hold_to_delete(db: &mut ProjectDb, id: EntryId) -> Result<Option<Head>, Error> {
    let head = sqlx::query_as(
        "select type_id, deleted_at is not null as deleted from entries where project_id = $1 and id = $2 for update",
    );
    Ok(head
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// `None` when this type has its only entry already.
pub async fn create(
    db: &mut ProjectDb,
    of: TypeId,
    single: bool,
    user: UserId,
) -> Result<Option<EntryId>, Error> {
    let id = EntryId::new();
    let made = sqlx::query(
        "insert into entries (project_id, id, type_id, single, created_by, changed_by) values ($1, $2, $3, $4, $5, $5)
         on conflict do nothing",
    )
    .bind(db.project)
    .bind(id)
    .bind(of)
    .bind(single)
    .bind(user)
    .execute(&mut **db)
    .await?;
    Ok((made.rows_affected() == 1).then_some(id))
}

pub async fn document(
    db: &mut ProjectDb,
    id: EntryId,
    language: &str,
    number: Option<i32>,
) -> Result<Option<(i32, Stored)>, Error> {
    let row: Option<(i32, Json<Stored>)> = sqlx::query_as(
        "select number, document from entry_versions
         where project_id = $1 and entry_id = $2 and language = $3 and ($4::integer is null or number = $4)
         order by number desc limit 1",
    )
    .bind(db.project)
    .bind(id)
    .bind(language)
    .bind(number)
    .fetch_optional(&mut **db)
    .await?;
    Ok(row.map(|(number, document)| (number, document.0)))
}

pub async fn versions(
    db: &mut ProjectDb,
    id: EntryId,
    language: &str,
    before: Option<i32>,
) -> Result<Vec<Version>, Error> {
    let rows = sqlx::query_as(
        "select v.number, v.saved_at, u.name as saved_by
         from entry_versions v left join actors u on u.id = v.saved_by
         where v.project_id = $1 and v.entry_id = $2 and v.language = $3 and ($4::integer is null or v.number < $4)
         order by v.number desc limit $5",
    );
    Ok(rows
        .bind(db.project)
        .bind(id)
        .bind(language)
        .bind(before)
        .bind(page())
        .fetch_all(&mut **db)
        .await?)
}

/// The types of those that exist and are not deleted. None of them can be deleted until the transaction ends.
pub async fn types_of(db: &mut ProjectDb, ids: &[Uuid]) -> Result<BTreeMap<Uuid, String>, Error> {
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "select e.id, t.key from entries e join content_types t on t.project_id = e.project_id and t.id = e.type_id
         where e.project_id = $1 and e.id = any($2) and e.deleted_at is null order by e.id for key share of e",
    )
    .bind(db.project)
    .bind(ids)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().collect())
}

pub struct NewVersion<'a> {
    pub entry: EntryId,
    pub of: TypeId,
    pub language: &'a str,
    pub number: i32,
    pub document: &'a Stored,
    pub title: Option<&'a str>,
    pub slug: Option<&'a str>,
    pub references: &'a [Reference],
    pub media: &'a [Uuid],
    /// Of its fields that can be found by their value.
    pub values: &'a [values::Row],
    pub user: UserId,
}

pub enum Saved {
    Done,
    /// Another entry of this type has the same address.
    AddressTaken,
    /// The paths of entries that another one has chosen already.
    Chosen(Vec<String>),
    /// Fields whose value another entry has, where no two may have the same.
    Same(Vec<FieldId>),
}

/// After anything but `Done`, the caller has to give up the transaction.
pub async fn save(db: &mut ProjectDb, new: NewVersion<'_>) -> Result<Saved, Error> {
    if !claim_slug(db, new.entry, new.of, new.language, new.slug).await? {
        return Ok(Saved::AddressTaken);
    }
    sqlx::query(
        "insert into entry_versions (project_id, entry_id, language, number, document, saved_by) values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .bind(new.number)
    .bind(Json(new.document))
    .bind(new.user)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "insert into entry_languages (project_id, entry_id, language, type_id, number, title, slug, changed_by)
         values ($1, $2, $3, $4, $5, $6, $7, $8)
         on conflict (project_id, entry_id, language) do update
         set number = excluded.number, title = excluded.title, slug = excluded.slug, changed_at = now(), changed_by = excluded.changed_by",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .bind(new.of)
    .bind(new.number)
    .bind(new.title)
    .bind(new.slug)
    .bind(new.user)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "delete from entry_references where project_id = $1 and entry_id = $2 and language = $3",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .execute(&mut **db)
    .await?;
    let targets: Vec<Uuid> = new.references.iter().map(|one| one.target).collect();
    let fields: Vec<Uuid> = new.references.iter().map(|one| one.field.0).collect();
    let once: Vec<bool> = new.references.iter().map(|one| one.once).collect();
    // In one order, so that two saves never wait for each other. The index decides who was first (ASVS 2.3.4).
    let taken: Vec<i32> = sqlx::query_scalar(
        "with wanted as (
             select * from unnest($4::uuid[], $5::uuid[], $6::boolean[]) with ordinality w (target_id, field_id, once, place)
         ), added as (
             insert into entry_references (project_id, entry_id, language, target_id, field_id, once, position)
             select $1, $2, $3, target_id, field_id, once, place from wanted order by target_id, field_id, place
             on conflict do nothing returning position
         )
         select place::integer from wanted where place not in (select position from added) order by place",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .bind(targets)
    .bind(fields)
    .bind(once)
    .fetch_all(&mut **db)
    .await?;
    if !taken.is_empty() {
        let found = taken.into_iter().filter_map(|place| {
            let place = usize::try_from(place).ok()?.checked_sub(1)?;
            Some(new.references.get(place)?.path.clone())
        });
        return Ok(Saved::Chosen(found.collect()));
    }
    let place = values::Place {
        entry: new.entry,
        language: new.language,
    };
    let same = values::keep_draft(db, place, new.values).await?;
    if !same.is_empty() {
        return Ok(Saved::Same(same));
    }
    sqlx::query(
        "delete from entry_media where project_id = $1 and entry_id = $2 and language = $3",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "insert into entry_media (project_id, entry_id, language, media_id) select $1, $2, $3, unnest($4::uuid[])",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.language)
    .bind(new.media)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "update entries set changed_at = now(), changed_by = $3 where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(new.entry)
    .bind(new.user)
    .execute(&mut **db)
    .await?;
    Ok(Saved::Done)
}

/// Two that want the same address wait for each other here, so the second one gets a clear answer.
pub async fn hold_slug(
    db: &mut ProjectDb,
    of: TypeId,
    language: &str,
    slug: &str,
) -> Result<(), Error> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended($1::text || $2 || ' ' || $3, 0))")
        .bind(of)
        .bind(language)
        .bind(slug)
        .execute(&mut **db)
        .await?;
    Ok(())
}

async fn claim_slug(
    db: &mut ProjectDb,
    entry: EntryId,
    of: TypeId,
    language: &str,
    slug: Option<&str>,
) -> Result<bool, Error> {
    let Some(slug) = slug else { return Ok(true) };
    hold_slug(db, of, language, slug).await?;
    let free = sqlx::query_scalar(
        "select not exists (select 1 from entry_languages
         where project_id = $1 and type_id = $2 and language = $3 and slug = $4 and entry_id <> $5)",
    );
    Ok(free
        .bind(db.project)
        .bind(of)
        .bind(language)
        .bind(slug)
        .bind(entry)
        .fetch_one(&mut **db)
        .await?)
}

/// Its addresses and values are free for others from now on. Returns when it will be erased.
pub async fn delete(
    db: &mut ProjectDb,
    id: EntryId,
    user: UserId,
) -> Result<OffsetDateTime, Error> {
    sqlx::query("update entry_languages set slug = null where project_id = $1 and entry_id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    values::forget(db, id).await?;
    let erase_at = sqlx::query_scalar(
        "update entries set deleted_at = now(), deleted_by = $3, erase_at = now() + interval '30 days'
         where project_id = $1 and id = $2 returning erase_at",
    );
    Ok(erase_at
        .bind(db.project)
        .bind(id)
        .bind(user)
        .fetch_one(&mut **db)
        .await?)
}

/// An address or a value that somebody else took stays with them. The next save of this entry asks for a new one.
pub async fn restore(db: &mut ProjectDb, id: EntryId, of: &ContentType) -> Result<(), Error> {
    sqlx::query(
        "update entries set deleted_at = null, deleted_by = null, erase_at = null where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .execute(&mut **db)
    .await?;
    let addresses = |field: &&Field| matches!(field.shape, Shape::Slug {});
    let slot = of.fields.iter().find(addresses).map(|field| &field.slot);
    let written = sqlx::query_as(
        "select l.language, g.main from entry_languages l join languages g on g.project_id = l.project_id and g.code = l.language
         where l.project_id = $1 and l.entry_id = $2",
    );
    let written: Vec<(String, bool)> = written
        .bind(db.project)
        .bind(id)
        .fetch_all(&mut **db)
        .await?;
    for (language, main) in written {
        let Some((_, document)) = document(db, id, &language, None).await? else {
            continue;
        };
        let place = values::Place {
            entry: id,
            language: &language,
        };
        let rows = values::rows(of, document.by_slot(), main, values::Of::Drafts);
        values::restore_draft(db, place, &rows).await?;
        let slug = slot.and_then(|slot| document.by_slot().get(slot));
        let slug = slug.and_then(Value::as_str);
        if slug.is_some() && claim_slug(db, id, of.id, &language, slug).await? {
            sqlx::query(
                "update entry_languages set slug = $4 where project_id = $1 and entry_id = $2 and language = $3",
            )
            .bind(db.project)
            .bind(id)
            .bind(&language)
            .bind(slug)
            .execute(&mut **db)
            .await?;
        }
    }
    Ok(())
}

/// Runs 30 days after the deletion. An entry that was restored in the meantime stays.
pub async fn erase(database: &PgPool, project: ProjectId, entry: EntryId) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let gone =
        sqlx::query("delete from entries where project_id = $1 and id = $2 and erase_at <= now()");
    let gone = gone.bind(project).bind(entry).execute(&mut *db).await?;
    if gone.rows_affected() == 1 {
        let client = Client::on_the_server();
        let target = ("entry", entry.0);
        audit::record_in(&mut db, &client, Action::EntryErased, None, target).await?;
    }
    db.commit().await
}
