//! The questions that websites ask. Each exists twice: once on published copies only, and once with drafts.
//! The delivery role has no right to the tables of the second one.

use serde_json::{Map, Value};
use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    access::KeyAccess,
    dto::{DeliveredLanguage, Listing},
    query::Filters,
};
use crate::{
    error::Error,
    modules::{
        projects::{
            access::ProjectDb,
            ids::{EntryId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
};

/// Which copies count.
pub struct Scope {
    /// The own environment, and production below it.
    environments: Vec<Uuid>,
    drafts: bool,
    preview: Option<EntryId>,
}

impl Scope {
    pub async fn new(db: &mut ProjectDb, access: &KeyAccess) -> Result<Self, Error> {
        let below = access.environment_kind != EnvironmentKind::Production;
        let environments = sqlx::query_scalar(
            "select id from environments where project_id = $1 and (id = $2 or ($3 and kind = 'production'))",
        );
        let environments = environments
            .bind(db.project)
            .bind(access.environment)
            .bind(below);
        Ok(Self {
            environments: environments.fetch_all(&mut **db).await?,
            drafts: access.drafts || access.preview.is_some(),
            preview: access.preview,
        })
    }
}

#[derive(sqlx::FromRow)]
pub struct Row {
    pub id: EntryId,
    pub r#type: String,
    pub language: String,
    pub languages: Vec<String>,
    pub slug: Option<String>,
    pub first_published_at: OffsetDateTime,
    pub published_at: OffsetDateTime,
    pub document: Json<Map<String, Value>>,
}

/// The newest copy of each entry and language among the environments in $2.
macro_rules! published {
    () => {
        "select p.entry_id, p.type_id, p.language, p.slug, p.document, p.first_published_at, p.published_at
         from published_documents p
         where p.project_id = $1 and p.environment_id = any($2) and not exists (
             select 1 from published_documents n
             where n.project_id = $1 and n.environment_id = any($2) and n.entry_id = p.entry_id and n.language = p.language
             and (n.published_at, n.environment_id) > (p.published_at, p.environment_id))"
    };
}

/// $3 is the one entry that is shown as a draft, or null for all of them.
macro_rules! drafts {
    () => {
        concat!(
            published!(),
            " and p.entry_id <> $3
             union all
             select l.entry_id, l.type_id, l.language, l.slug, v.document, e.created_at, l.changed_at
             from entry_languages l
             join entries e on e.project_id = l.project_id and e.id = l.entry_id and e.deleted_at is null
             join entry_versions v on v.project_id = l.project_id and v.entry_id = l.entry_id
                  and v.language = l.language and v.number = l.number
             where l.project_id = $1 and ($3::uuid is null or l.entry_id = $3)"
        )
    };
}

/// One query over published copies and the same with drafts. `d.document` also holds the values that
/// the main language ($4) shares with the others.
macro_rules! both {
    ($select:expr, $rest:expr) => {
        (
            concat!(
                "with live as not materialized (",
                published!(),
                " and $3::uuid is null) select ",
                $select,
                " ",
                from!(),
                $rest
            ),
            concat!(
                "with live as not materialized (",
                drafts!(),
                ") select ",
                $select,
                " ",
                from!(),
                $rest
            ),
        )
    };
}

macro_rules! from {
    () => {
        "from live l
         join content_types t on t.project_id = $1 and t.id = l.type_id
         left join live m on m.entry_id = l.entry_id and m.language = $4 and l.language <> $4
         cross join lateral (select coalesce(m.document - array(
             select f.key from content_fields f where f.project_id = $1 and f.type_id = l.type_id and f.localized
         ), '{}') || l.document as document) d "
    };
}

macro_rules! rows {
    ($rest:expr) => {
        both!(
            "l.entry_id as id, t.key as type, l.language,
             array(select o.language from live o where o.entry_id = l.entry_id order by o.language) as languages,
             l.slug, l.first_published_at, l.published_at, d.document",
            $rest
        )
    };
}

macro_rules! filtered {
    () => {
        "where l.type_id = $5 and l.language = $6 and d.document @> $7
         and not exists (
             select 1 from unnest($8::text[], $9::jsonb[], $10::jsonb[]) r (key, least, most)
             where d.document -> r.key is null or d.document -> r.key < r.least or d.document -> r.key > r.most)"
    };
}

const fn chosen(scope: &Scope, both: (&'static str, &'static str)) -> &'static str {
    if scope.drafts { both.1 } else { both.0 }
}

pub struct Place<'a> {
    pub scope: &'a Scope,
    pub main: &'a str,
    pub language: &'a str,
}

/// Returns one page, and how many there are on all pages.
/// ponytail: filters and sorting read every entry of the type. Add an index table when a project has many thousands.
pub async fn list(
    db: &mut ProjectDb,
    place: &Place<'_>,
    of: TypeId,
    listing: &Listing,
    filters: &Filters,
) -> Result<(Vec<Row>, i64), Error> {
    let keys: Vec<&str> = filters
        .ranges
        .iter()
        .map(|range| range.key.as_str())
        .collect();
    let ends = |end: fn(&super::query::Range) -> &Option<Value>| -> Vec<Option<Json<&Value>>> {
        let ends = filters.ranges.iter().map(end);
        ends.map(|value| value.as_ref().map(Json)).collect()
    };
    let (least, most) = (ends(|range| &range.least), ends(|range| &range.most));
    let scope = place.scope;
    let total = sqlx::query_scalar(chosen(scope, both!("count(*)", filtered!())))
        .bind(db.project)
        .bind(&scope.environments)
        .bind(scope.preview)
        .bind(place.main)
        .bind(of)
        .bind(place.language)
        .bind(Json(&filters.equal))
        .bind(&keys)
        .bind(&least)
        .bind(&most)
        .fetch_one(&mut **db)
        .await?;
    let rows = sqlx::query_as(chosen(
        scope,
        rows!(concat!(
            filtered!(),
            " order by case when not $12 then d.document -> $11 end asc nulls last,
                       case when $12 then d.document -> $11 end desc nulls last,
                       l.first_published_at desc, l.entry_id desc
              limit $13 offset $14"
        )),
    ));
    let rows = rows
        .bind(db.project)
        .bind(&scope.environments)
        .bind(scope.preview)
        .bind(place.main)
        .bind(of)
        .bind(place.language)
        .bind(Json(&filters.equal))
        .bind(&keys)
        .bind(&least)
        .bind(&most)
        .bind(&filters.sort)
        .bind(filters.largest_first)
        .bind(listing.per_page)
        .bind((listing.page - 1) * listing.per_page)
        .fetch_all(&mut **db)
        .await?;
    Ok((rows, total))
}

/// By its ID or its address. With neither, the only entry of a type.
pub async fn one(
    db: &mut ProjectDb,
    place: &Place<'_>,
    of: TypeId,
    id: Option<Uuid>,
    slug: Option<&str>,
) -> Result<Option<Row>, Error> {
    let row = sqlx::query_as(chosen(
        place.scope,
        rows!(
            "where l.type_id = $5 and l.language = $6 and ($7::uuid is null or l.entry_id = $7) and ($8::text is null or l.slug = $8)
             order by l.published_at desc, l.entry_id desc limit 1"
        ),
    ));
    Ok(row
        .bind(db.project)
        .bind(&place.scope.environments)
        .bind(place.scope.preview)
        .bind(place.main)
        .bind(of)
        .bind(place.language)
        .bind(id)
        .bind(slug)
        .fetch_optional(&mut **db)
        .await?)
}

/// Each in the language that was asked for, or else in the main one.
pub async fn of_ids(
    db: &mut ProjectDb,
    place: &Place<'_>,
    ids: &[Uuid],
) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(chosen(
        place.scope,
        rows!(
            "where l.entry_id = any($6) and (l.language = $5 or (l.language = $4 and not exists (
                 select 1 from live o where o.entry_id = l.entry_id and o.language = $5)))"
        ),
    ));
    Ok(rows
        .bind(db.project)
        .bind(&place.scope.environments)
        .bind(place.scope.preview)
        .bind(place.main)
        .bind(place.language)
        .bind(ids)
        .fetch_all(&mut **db)
        .await?)
}

pub async fn languages(db: &mut ProjectDb) -> Result<Vec<DeliveredLanguage>, Error> {
    let rows = sqlx::query_as(
        "select code, main from languages where project_id = $1 order by main desc, code",
    );
    Ok(rows.bind(db.project).fetch_all(&mut **db).await?)
}
