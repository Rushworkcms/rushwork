//! Values that can be found by an index. Every value of a field with the setting `filter` or `unique` has a row of its
//! own, written in the transaction that writes the document.

use std::collections::BTreeSet;

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use sqlx::types::Json;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::{
    convert::present,
    decimal,
    document::Problem,
    dto::{ContentType, Field},
    jobs::{
        self,
        store::{NewJob, Work},
    },
    settings::Condition,
    shape::{Schema, Shape},
    stored::Stored,
    types,
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EntryId, EnvironmentId, FieldId, JobId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
};

/// Order and ranges look at no more of a text than this.
const WORDS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Rule {
    Filter,
    Unique,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum IndexState {
    Pending,
    Ready,
    Failed,
}

/// One value in the forms that an index can hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub exact: Uuid,
    pub words: Option<String>,
    pub number: Option<f64>,
    pub whole: Option<i64>,
    pub moment: Option<OffsetDateTime>,
}

fn moment(text: &str) -> Option<OffsetDateTime> {
    let whole = if text.len() == 10 {
        format!("{text}T00:00:00Z")
    } else {
        text.to_owned()
    };
    OffsetDateTime::parse(&whole, &Rfc3339).ok()
}

impl Found {
    /// `value` is one that the shape allows, and no list.
    pub fn of(shape: &Shape, value: &Value) -> Option<Self> {
        let text = match value {
            Value::String(text) => text.clone(),
            Value::Bool(yes) => yes.to_string(),
            // 5 and 5.0 are one number, and so are 0 and -0.
            Value::Number(number) => (number.as_f64()? + 0.0).to_string(),
            _ => return None,
        };
        let digest = Sha256::digest(text.as_bytes());
        let mut found = Self {
            exact: Uuid::from_slice(digest.get(..16)?).ok()?,
            words: None,
            number: None,
            whole: None,
            moment: None,
        };
        match shape {
            Shape::Text { .. } | Shape::Slug {} => {
                found.words = Some(text.chars().take(WORDS).collect());
            }
            Shape::Number { .. } => found.number = value.as_f64(),
            Shape::YesNo {} => {
                found.number = value.as_bool().map(|yes| f64::from(u8::from(yes)));
            }
            Shape::Decimal { places, .. } => found.whole = decimal::parse(&text, *places).ok(),
            Shape::Date {} | Shape::DateTime {} => found.moment = moment(&text),
            _ => {}
        }
        Some(found)
    }
}

pub struct Row {
    pub field: FieldId,
    /// From 1 on. Higher only in a field that takes several values.
    position: i32,
    pub found: Found,
}

/// Who asks for a document: editors with `Drafts`, and websites with `Copies`, which never get a private field.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Of {
    Drafts,
    Copies,
}

fn wants(field: &Field, of: Of) -> impl Iterator<Item = Rule> {
    let there = field.active() && (of == Of::Drafts || field.is_public());
    let filter = there && field.settings.filter;
    let unique = there && field.settings.unique;
    let rules = [(filter, Rule::Filter), (unique, Rule::Unique)].into_iter();
    rules.filter_map(|(wanted, rule)| wanted.then_some(rule))
}

/// `main` is whether the document is in the main language, which holds the values that all languages share.
pub fn rows(of: &ContentType, values: &Map<String, Value>, main: bool, who: Of) -> Vec<Row> {
    let mut wanted = of
        .fields
        .iter()
        .filter(|field| (main || field.localized) && wants(field, who).next().is_some())
        .peekable();
    if wanted.peek().is_none() {
        return Vec::new();
    }
    let values = &*present(of, values);
    let shown = wanted.filter(|field| field.is_shown(of, values, |field| &field.slot));
    let rows = shown.flat_map(|field| {
        let each = match values.get(&field.slot) {
            Some(Value::Array(several)) => several.as_slice(),
            Some(value) => std::slice::from_ref(value),
            None => &[],
        };
        (1..).zip(each).filter_map(|(position, value)| {
            Some(Row {
                field: field.id,
                position,
                found: Found::of(&field.shape, value)?,
            })
        })
    });
    rows.collect()
}

/// Says which field it is, and never which other entry has the value (ASVS 13.4.1).
pub fn problems(of: &ContentType, fields: &[FieldId], problem: &'static str) -> Vec<Problem> {
    let there = of.fields.iter().filter(|field| fields.contains(&field.id));
    there
        .map(|field| Problem::new(field.key.as_str(), problem))
        .collect()
}

/// Rows as the lists that a statement takes.
struct Lists<'a> {
    fields: Vec<FieldId>,
    positions: Vec<i32>,
    exact: Vec<Uuid>,
    words: Vec<Option<&'a str>>,
    numbers: Vec<Option<f64>>,
    wholes: Vec<Option<i64>>,
    moments: Vec<Option<OffsetDateTime>>,
}

impl<'a> Lists<'a> {
    fn new(rows: &[&'a Row]) -> Self {
        let found = || rows.iter().map(|row| &row.found);
        Self {
            fields: rows.iter().map(|row| row.field).collect(),
            positions: rows.iter().map(|row| row.position).collect(),
            exact: found().map(|found| found.exact).collect(),
            words: found().map(|found| found.words.as_deref()).collect(),
            numbers: found().map(|found| found.number).collect(),
            wholes: found().map(|found| found.whole).collect(),
            moments: found().map(|found| found.moment).collect(),
        }
    }
}

/// The document that rows belong to.
#[derive(Clone, Copy)]
pub struct Place<'a> {
    pub entry: EntryId,
    pub language: &'a str,
}

/// Puts the rows of a saved document in the place of the earlier ones. Returns the fields whose value another entry has.
/// The unique index decides that, so of two who save at the same moment one is told (ASVS 2.3.4).
pub async fn keep_draft(
    db: &mut ProjectDb,
    place: Place<'_>,
    rows: &[Row],
) -> Result<Vec<FieldId>, Error> {
    sqlx::query(
        "delete from entry_values where project_id = $1 and entry_id = $2 and language = $3",
    )
    .bind(db.project)
    .bind(place.entry)
    .bind(place.language)
    .execute(&mut **db)
    .await?;
    add_draft(db, place, &rows.iter().collect::<Vec<_>>(), true).await
}

/// A value that another entry took meanwhile stays with that one. The next save of this entry asks for a new one.
pub async fn restore_draft(
    db: &mut ProjectDb,
    place: Place<'_>,
    rows: &[Row],
) -> Result<(), Error> {
    let lost = keep_draft(db, place, rows).await?;
    let rows = rows.iter().filter(|row| lost.contains(&row.field));
    add_draft(db, place, &rows.collect::<Vec<_>>(), false).await?;
    Ok(())
}

/// Those of the fields in which no two may have the same value. A type that turns the rule off waits for this
/// transaction, so it finds every row that holds a value. `None` is development.
async fn no_two(
    db: &mut ProjectDb,
    environment: Option<EnvironmentId>,
    fields: &[FieldId],
) -> Result<Vec<FieldId>, Error> {
    let found = sqlx::query_scalar(
        "select i.field_id from field_indexes i join environments e on e.project_id = i.project_id and e.id = i.environment_id
         where i.project_id = $1 and i.field_id = any ($3) and i.rule = 'unique' and i.state = 'ready'
           and case when $2::uuid is null then e.kind = 'development' else e.id = $2 end
         order by i.field_id for share of i",
    );
    Ok(found
        .bind(db.project)
        .bind(environment)
        .bind(fields)
        .fetch_all(&mut **db)
        .await?)
}

async fn add_draft(
    db: &mut ProjectDb,
    place: Place<'_>,
    rows: &[&Row],
    take: bool,
) -> Result<Vec<FieldId>, Error> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let lists = Lists::new(rows);
    let alone = if take {
        no_two(db, None, &lists.fields).await?
    } else {
        Vec::new()
    };
    let lost = sqlx::query_scalar(
        "with wanted as (
             select * from unnest($4::uuid[], $5::integer[], $6::uuid[], $7::text[], $8::float8[], $9::bigint[], $10::timestamptz[])
                  w (field_id, position, exact, words, number, whole, moment)
         ), added as (
             insert into entry_values (project_id, entry_id, language, field_id, position, exact, words, number, whole, moment, taken)
             select $1, $2, $3, w.field_id, w.position, w.exact, w.words, w.number, w.whole, w.moment, w.field_id = any ($11)
             from wanted w order by w.field_id, w.exact, w.position
             on conflict do nothing returning field_id, position
         )
         select distinct field_id from wanted where (field_id, position) not in (select field_id, position from added)",
    );
    Ok(lost
        .bind(db.project)
        .bind(place.entry)
        .bind(place.language)
        .bind(lists.fields)
        .bind(lists.positions)
        .bind(lists.exact)
        .bind(lists.words)
        .bind(lists.numbers)
        .bind(lists.wholes)
        .bind(lists.moments)
        .bind(alone)
        .fetch_all(&mut **db)
        .await?)
}

/// Everybody can have the values of a deleted entry.
pub async fn forget(db: &mut ProjectDb, entry: EntryId) -> Result<(), Error> {
    sqlx::query("delete from entry_values where project_id = $1 and entry_id = $2")
        .bind(db.project)
        .bind(entry)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// An environment whose websites get a copy, with the types that it reads the copy with.
pub struct View {
    environment: EnvironmentId,
    schema: Schema,
}

/// Those that show what is published to `source` and find something by its values.
pub async fn views(
    db: &mut ProjectDb,
    source: EnvironmentId,
    kind: EnvironmentKind,
) -> Result<Vec<View>, Error> {
    let found: Vec<(EnvironmentId, EnvironmentKind)> = sqlx::query_as(
        "select e.id, e.kind from environments e where e.project_id = $1 and (e.id = $2 or $3)
         and exists (select 1 from field_indexes i where i.project_id = $1 and i.environment_id = e.id) order by e.id",
    )
    .bind(db.project)
    .bind(source)
    .bind(kind == EnvironmentKind::Production)
    .fetch_all(&mut **db)
    .await?;
    let mut views = Vec::with_capacity(found.len());
    for (environment, kind) in found {
        views.push(View {
            environment,
            schema: types::delivered_schema(db, environment, kind).await?,
        });
    }
    Ok(views)
}

/// For all these copies at once, so that two entries of a release can swap their values.
pub async fn free_copies(
    db: &mut ProjectDb,
    source: EnvironmentId,
    copies: &[(EntryId, &str)],
) -> Result<(), Error> {
    let (entries, languages): (Vec<EntryId>, Vec<&str>) = copies.iter().copied().unzip();
    sqlx::query(
        "delete from published_values v using unnest($3::uuid[], $4::text[]) w (entry, language)
         where v.project_id = $1 and v.source_id = $2 and v.entry_id = w.entry and v.language = w.language",
    )
    .bind(db.project)
    .bind(source)
    .bind(entries)
    .bind(languages)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Like `keep_draft`, for a copy that was just written. Only its own environment asks whether a value is taken.
pub async fn keep_copy(
    db: &mut ProjectDb,
    views: &[View],
    (source, of): (EnvironmentId, TypeId),
    place: Place<'_>,
    (document, main): (&Stored, bool),
) -> Result<Vec<FieldId>, Error> {
    free_copies(db, source, &[(place.entry, place.language)]).await?;
    let mut lost = Vec::new();
    for view in views {
        let Some(of) = view.schema.by_id(of) else {
            continue;
        };
        let rows = rows(of, document.by_slot(), main, Of::Copies);
        let rows: Vec<&Row> = rows.iter().collect();
        lost.extend(add_copy(db, view.environment, source, place, &rows).await?);
    }
    Ok(lost)
}

async fn add_copy(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    source: EnvironmentId,
    place: Place<'_>,
    rows: &[&Row],
) -> Result<Vec<FieldId>, Error> {
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let lists = Lists::new(rows);
    let alone = if environment == source {
        no_two(db, Some(environment), &lists.fields).await?
    } else {
        Vec::new()
    };
    let lost = sqlx::query_scalar(
        "with wanted as (
             select * from unnest($4::uuid[], $5::integer[], $6::uuid[], $7::text[], $8::float8[], $9::bigint[], $10::timestamptz[])
                  w (field_id, position, exact, words, number, whole, moment)
         ), added as (
             insert into published_values (project_id, entry_id, language, environment_id, source_id, field_id, position, exact, words, number, whole, moment, taken)
             select $1, $2, $3, $11, $12, w.field_id, w.position, w.exact, w.words, w.number, w.whole, w.moment, w.field_id = any ($13)
             from wanted w order by w.field_id, w.exact, w.position
             on conflict do nothing returning field_id, position
         )
         select distinct field_id from wanted where (field_id, position) not in (select field_id, position from added)",
    );
    Ok(lost
        .bind(db.project)
        .bind(place.entry)
        .bind(place.language)
        .bind(lists.fields)
        .bind(lists.positions)
        .bind(lists.exact)
        .bind(lists.words)
        .bind(lists.numbers)
        .bind(lists.wholes)
        .bind(lists.moments)
        .bind(environment)
        .bind(source)
        .bind(alone)
        .fetch_all(&mut **db)
        .await?)
}

/// The fields of an environment for which this is ready.
pub async fn ready(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    rule: Rule,
) -> Result<BTreeSet<Uuid>, Error> {
    let fields: Vec<Uuid> = sqlx::query_scalar(
        "select field_id from field_indexes where project_id = $1 and environment_id = $2 and rule = $3 and state = 'ready'",
    )
    .bind(db.project)
    .bind(environment)
    .bind(rule)
    .fetch_all(&mut **db)
    .await?;
    Ok(fields.into_iter().collect())
}

/// A field, a language, and the hash of a value.
pub type Taken = (Uuid, String, Uuid);

/// Who has these values in an environment where nobody else may.
pub async fn owners(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    values: &[&Taken],
) -> Result<Vec<(Taken, Uuid)>, Error> {
    let rows: Vec<(Uuid, String, Uuid, Uuid)> = sqlx::query_as(
        "select v.field_id, v.language, v.exact, v.entry_id from unnest($3::uuid[], $4::text[], $5::uuid[]) w (field, language, exact)
         join published_values v on v.project_id = $1 and v.environment_id = $2 and v.field_id = w.field
              and v.language = w.language and v.exact = w.exact and v.taken",
    )
    .bind(db.project)
    .bind(environment)
    .bind(values.iter().map(|one| one.0).collect::<Vec<_>>())
    .bind(values.iter().map(|one| one.1.as_str()).collect::<Vec<_>>())
    .bind(values.iter().map(|one| one.2).collect::<Vec<_>>())
    .fetch_all(&mut **db)
    .await?;
    let rows = rows.into_iter();
    Ok(rows
        .map(|(field, language, exact, entry)| ((field, language, exact), entry))
        .collect())
}

/// Everything about a field that its rows depend on. A new name in the API changes none of it.
#[derive(PartialEq)]
struct Made<'a> {
    slot: &'a str,
    localized: bool,
    private: bool,
    /// Only where it says how a value is read, and not only which ones are allowed.
    shape: Option<&'a Shape>,
    shown: Option<(&'a str, Option<&'a Shape>, &'a super::settings::Holds)>,
}

impl<'a> Made<'a> {
    fn new(of: &'a ContentType, field: &'a Field) -> Self {
        fn read(field: &Field) -> Option<&Shape> {
            let matters = !field.earlier.is_empty() || matches!(field.shape, Shape::Decimal { .. });
            matters.then_some(&field.shape)
        }
        let shown = field.settings.visible_when.as_ref();
        Self {
            slot: &field.slot,
            localized: field.localized,
            private: field.settings.private,
            shape: read(field),
            shown: shown.and_then(|Condition { field, is }| {
                let other = of.fields.iter().find(|other| other.key == *field)?;
                Some((other.slot.as_str(), read(other), is))
            }),
        }
    }
}

/// Brings the rules of an environment in line with a type that was just published there, and adds the work that this
/// needs. Somebody who saves meanwhile by the earlier type is waited for: the work reads each entry after locking it.
/// Rows of a field that nobody asks for any more go at once.
pub async fn settle(
    db: &mut ProjectDb,
    (environment, kind): (EnvironmentId, EnvironmentKind),
    before: Option<&ContentType>,
    (new, version): (&ContentType, i32),
    by: UserId,
) -> Result<Vec<JobId>, Error> {
    let who = if kind == EnvironmentKind::Development {
        Of::Drafts
    } else {
        Of::Copies
    };
    let all: Vec<FieldId> = new.fields.iter().map(|field| field.id).collect();
    let there: Vec<(FieldId, Rule, IndexState)> = sqlx::query_as(
        "select field_id, rule, state from field_indexes where project_id = $1 and environment_id = $2 and field_id = any ($3)",
    )
    .bind(db.project)
    .bind(environment)
    .bind(&all)
    .fetch_all(&mut **db)
    .await?;
    let wanted: Vec<(&Field, Rule)> = new
        .fields
        .iter()
        .flat_map(|field| wants(field, who).map(move |rule| (field, rule)))
        .collect();
    if there.is_empty() && wanted.is_empty() {
        return Ok(Vec::new());
    }
    let same = |field: &Field| {
        let mut old = before.into_iter().flat_map(|old| {
            let field = old.fields.iter().find(|before| before.id == field.id);
            field.map(|before| Made::new(old, before))
        });
        old.next().is_some_and(|old| old == Made::new(new, field))
    };
    let ready = |field: &Field, rule: Rule| there.contains(&(field.id, rule, IndexState::Ready));
    let open: Vec<(FieldId, Rule)> = wanted
        .iter()
        .filter(|(field, rule)| !(ready(field, *rule) && same(field)))
        .map(|(field, rule)| (field.id, *rule))
        .collect();
    let (fields, rules): (Vec<FieldId>, Vec<Rule>) =
        wanted.iter().map(|(field, rule)| (field.id, *rule)).unzip();
    sqlx::query(
        "delete from field_indexes where project_id = $1 and environment_id = $2 and field_id = any ($3)
         and (field_id, rule) not in (select * from unnest($4::uuid[], $5::text[]))",
    )
    .bind(db.project)
    .bind(environment)
    .bind(&all)
    .bind(&fields)
    .bind(&rules)
    .execute(&mut **db)
    .await?;
    let stale = new.fields.iter().filter(|field| {
        let any = wanted.iter().any(|(wanted, _)| wanted.id == field.id);
        !any || !same(field)
    });
    let stale: Vec<FieldId> = stale.map(|field| field.id).collect();
    let free = wanted
        .iter()
        .filter(|(field, rule)| *rule == Rule::Unique && !open.contains(&(field.id, Rule::Unique)));
    let held: Vec<FieldId> = free.map(|(field, _)| field.id).collect();
    clear(db, environment, kind, (&all, &stale, &held)).await?;
    let (fields, rules): (Vec<FieldId>, Vec<Rule>) = open.iter().copied().unzip();
    sqlx::query(
        "insert into field_indexes (project_id, environment_id, field_id, rule) select $1, $2, * from unnest($3::uuid[], $4::text[])
         on conflict (project_id, environment_id, field_id, rule) do update set state = 'pending', changed_at = now()",
    )
    .bind(db.project)
    .bind(environment)
    .bind(&fields)
    .bind(&rules)
    .execute(&mut **db)
    .await?;
    let mut added = Vec::with_capacity(open.len());
    for (field, rule) in open {
        let new = NewJob {
            of: new.id,
            version,
            work: Work::Index(environment, field, rule),
            by,
        };
        added.push(jobs::store::add(db, new).await?);
    }
    Ok(added)
}

/// What a preparing job writes for some entries.
pub struct Refill<'a> {
    pub of: &'a ContentType,
    pub field: FieldId,
    pub environment: EnvironmentId,
    pub kind: EnvironmentKind,
}

/// A stored document, where it is from, and whether it is in the main language.
#[derive(sqlx::FromRow)]
struct Document {
    /// `None` is a draft.
    source: Option<EnvironmentId>,
    entry_id: EntryId,
    language: String,
    main: bool,
    document: Json<Stored>,
}

impl Refill<'_> {
    /// Entries after the last one, held so that nobody changes them until the step is over.
    pub async fn entries(
        &self,
        db: &mut ProjectDb,
        after: Option<Uuid>,
        count: i64,
    ) -> Result<Vec<Uuid>, Error> {
        let entries = sqlx::query_scalar(
            "select id from entries e where project_id = $1 and type_id = $2 and deleted_at is null and ($3::uuid is null or id > $3)
             and ($5 or exists (select 1 from published_documents p join environments v on v.project_id = p.project_id and v.id = p.environment_id
                                where p.project_id = $1 and p.entry_id = e.id and (v.id = $6 or v.kind = 'production')))
             order by id limit $4 for no key update",
        );
        Ok(entries
            .bind(db.project)
            .bind(self.of.id)
            .bind(after)
            .bind(count)
            .bind(self.kind == EnvironmentKind::Development)
            .bind(self.environment)
            .fetch_all(&mut **db)
            .await?)
    }

    pub async fn count(&self, db: &mut ProjectDb) -> Result<i64, Error> {
        let count = sqlx::query_scalar(
            "select count(*) from entries e where project_id = $1 and type_id = $2 and deleted_at is null
             and ($3 or exists (select 1 from published_documents p join environments v on v.project_id = p.project_id and v.id = p.environment_id
                                where p.project_id = $1 and p.entry_id = e.id and (v.id = $4 or v.kind = 'production')))",
        );
        Ok(count
            .bind(db.project)
            .bind(self.of.id)
            .bind(self.kind == EnvironmentKind::Development)
            .bind(self.environment)
            .fetch_one(&mut **db)
            .await?)
    }

    /// Writes the rows of the one field again, for drafts and for every copy that the environment shows.
    pub async fn write(&self, db: &mut ProjectDb, entries: &[Uuid]) -> Result<(), Error> {
        let documents: Vec<Document> = sqlx::query_as(
            "select p.environment_id as source, p.entry_id, p.language, g.main, p.document from published_documents p
             join environments v on v.project_id = p.project_id and v.id = p.environment_id
             join languages g on g.project_id = p.project_id and g.code = p.language
             where p.project_id = $1 and p.entry_id = any ($2) and (v.id = $3 or v.kind = 'production')
             union all
             select null, l.entry_id, l.language, g.main, v.document from entry_languages l
             join languages g on g.project_id = l.project_id and g.code = l.language
             join entry_versions v on v.project_id = l.project_id and v.entry_id = l.entry_id and v.language = l.language and v.number = l.number
             where $4 and l.project_id = $1 and l.entry_id = any ($2)",
        )
        .bind(db.project)
        .bind(entries)
        .bind(self.environment)
        .bind(self.kind == EnvironmentKind::Development)
        .fetch_all(&mut **db)
        .await?;
        sqlx::query(
            "delete from published_values where project_id = $1 and environment_id = $2 and field_id = $3 and entry_id = any ($4)",
        )
        .bind(db.project)
        .bind(self.environment)
        .bind(self.field)
        .bind(entries)
        .execute(&mut **db)
        .await?;
        if self.kind == EnvironmentKind::Development {
            sqlx::query(
                "delete from entry_values where project_id = $1 and field_id = $2 and entry_id = any ($3)",
            )
            .bind(db.project)
            .bind(self.field)
            .bind(entries)
            .execute(&mut **db)
            .await?;
        }
        for one in &documents {
            let who = if one.source.is_some() {
                Of::Copies
            } else {
                Of::Drafts
            };
            let rows = rows(self.of, one.document.by_slot(), one.main, who);
            let rows: Vec<&Row> = rows.iter().filter(|row| row.field == self.field).collect();
            let place = Place {
                entry: one.entry_id,
                language: &one.language,
            };
            // The rule is not on yet, so nothing can be taken.
            match one.source {
                Some(source) => add_copy(db, self.environment, source, place, &rows).await?,
                None => add_draft(db, place, &rows, false).await?,
            };
        }
        Ok(())
    }

    /// Up to 20 entries that have a value which another one has too. Those with the same one stand together.
    pub async fn doubles(&self, db: &mut ProjectDb) -> Result<Vec<Uuid>, Error> {
        let rows: Vec<Uuid> = sqlx::query_scalar(
            "with held as (
                 select false as draft, entry_id, language, exact from published_values
                 where project_id = $1 and environment_id = $2 and source_id = $2 and field_id = $3
                 union all
                 select true, entry_id, language, exact from entry_values where $4 and project_id = $1 and field_id = $3
             ), counted as (
                 select *, count(*) over (partition by draft, language, exact) as others from held
             )
             select entry_id from counted where others > 1 order by exact, entry_id limit 100",
        )
        .bind(db.project)
        .bind(self.environment)
        .bind(self.field)
        .bind(self.kind == EnvironmentKind::Development)
        .fetch_all(&mut **db)
        .await?;
        let mut found = Vec::new();
        for entry in rows {
            if found.len() < 20 && !found.contains(&entry) {
                found.push(entry);
            }
        }
        Ok(found)
    }

    /// From here on the index of the database refuses a second one. The caller holds the project alone.
    pub async fn take(&self, db: &mut ProjectDb) -> Result<(), Error> {
        sqlx::query(
            "update published_values set taken = true where project_id = $1 and environment_id = $2 and source_id = $2 and field_id = $3",
        )
        .bind(db.project)
        .bind(self.environment)
        .bind(self.field)
        .execute(&mut **db)
        .await?;
        if self.kind == EnvironmentKind::Development {
            sqlx::query(
                "update entry_values set taken = true where project_id = $1 and field_id = $2",
            )
            .bind(db.project)
            .bind(self.field)
            .execute(&mut **db)
            .await?;
        }
        Ok(())
    }

    pub async fn mark(
        &self,
        db: &mut ProjectDb,
        rule: Rule,
        state: IndexState,
    ) -> Result<(), Error> {
        sqlx::query(
            "update field_indexes set state = $5, changed_at = now()
             where project_id = $1 and environment_id = $2 and field_id = $3 and rule = $4",
        )
        .bind(db.project)
        .bind(self.environment)
        .bind(self.field)
        .bind(rule)
        .bind(state)
        .execute(&mut **db)
        .await?;
        Ok(())
    }
}

/// Takes the rows of the stale fields away, and the rule from all that are not in the last list.
async fn clear(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    kind: EnvironmentKind,
    (all, stale, held): (&[FieldId], &[FieldId], &[FieldId]),
) -> Result<(), Error> {
    sqlx::query("delete from published_values where project_id = $1 and environment_id = $2 and field_id = any ($3)")
        .bind(db.project)
        .bind(environment)
        .bind(stale)
        .execute(&mut **db)
        .await?;
    sqlx::query(
        "update published_values set taken = false where project_id = $1 and environment_id = $2 and taken
         and field_id = any ($3) and field_id <> all ($4)",
    )
    .bind(db.project)
    .bind(environment)
    .bind(all)
    .bind(held)
    .execute(&mut **db)
    .await?;
    if kind != EnvironmentKind::Development {
        return Ok(());
    }
    sqlx::query("delete from entry_values where project_id = $1 and field_id = any ($2)")
        .bind(db.project)
        .bind(stale)
        .execute(&mut **db)
        .await?;
    sqlx::query(
        "update entry_values set taken = false where project_id = $1 and taken and field_id = any ($2) and field_id <> all ($3)",
    )
    .bind(db.project)
    .bind(all)
    .bind(held)
    .execute(&mut **db)
    .await?;
    Ok(())
}
