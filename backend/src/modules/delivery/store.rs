//! The questions that websites ask. Each exists twice: once on published copies only, and once with drafts.
//! The delivery role has no right to the tables of the second one.

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::Value;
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
        content::{dto::Field, shape::Schema, stored::Stored},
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
    /// By the key of the type.
    sharing: Json<BTreeMap<String, Sharing>>,
}

/// What the main language of a type shares with the others.
#[derive(Serialize)]
struct Sharing {
    /// The slots of the fields that each language has for itself.
    own: Vec<String>,
    /// The others. A translation can still hold values from before they were shared.
    shared: Vec<String>,
    address: bool,
}

impl Scope {
    pub async fn new(
        db: &mut ProjectDb,
        access: &KeyAccess,
        schema: &Schema,
    ) -> Result<Self, Error> {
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
            sharing: Json(
                schema
                    .0
                    .iter()
                    .map(|(key, of)| {
                        let slots = |localized: bool| {
                            let fields = of.fields.iter();
                            let fields = fields.filter(|field| field.localized == localized);
                            let slots = fields.flat_map(Field::slots);
                            slots.map(str::to_owned).collect()
                        };
                        let sharing = Sharing {
                            own: slots(true),
                            shared: slots(false),
                            address: of.shares_address(),
                        };
                        (key.clone(), sharing)
                    })
                    .collect(),
            ),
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
    pub document: Json<Stored>,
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
/// the main language ($4) shares with the others. $5 says for each type what that is.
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
         cross join lateral (select case when m.document is null then l.document else (m.document - array(
             select jsonb_array_elements_text($5 -> t.key -> 'own')
         )) || (l.document - array(
             select jsonb_array_elements_text($5 -> t.key -> 'shared')
         )) end as document) d "
    };
}

/// Its own one, or the one of the main language where that counts for all.
macro_rules! address {
    () => {
        "case when ($5 -> t.key ->> 'address')::boolean then coalesce(m.slug, l.slug) else l.slug end"
    };
}

macro_rules! rows {
    ($rest:expr) => {
        both!(
            concat!(
                "l.entry_id as id, t.key as type, l.language,
                 array(select o.language from live o where o.entry_id = l.entry_id order by o.language) as languages, ",
                address!(),
                " as slug, l.first_published_at, l.published_at, d.document"
            ),
            $rest
        )
    };
}

/// Opening a document costs far more than finding it. So a list without a filter opens only those of its page.
macro_rules! filtered {
    () => {
        "where l.type_id = $6 and l.language = $7 and ($8 = '{}' or d.document @> $8)
         and not exists (
             select 1 from unnest($9::text[], $10::jsonb[], $11::jsonb[]) r (slot, least, most)
             where coalesce(d.document -> r.slot, 'null') = 'null' or d.document -> r.slot < r.least or d.document -> r.slot > r.most)"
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
/// ponytail: a filter or a sorting opens every entry of the type. Add an index table when a type has many thousands.
pub async fn list(
    db: &mut ProjectDb,
    place: &Place<'_>,
    of: TypeId,
    listing: &Listing,
    filters: &Filters,
) -> Result<(Vec<Row>, i64), Error> {
    // PostgreSQL would soon keep one plan for all lists. That one opens every entry, whatever was asked for.
    sqlx::query("set local plan_cache_mode = force_custom_plan")
        .execute(&mut **db)
        .await?;
    let slots: Vec<&str> = filters
        .ranges
        .iter()
        .map(|range| range.slot.as_str())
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
        .bind(&scope.sharing)
        .bind(of)
        .bind(place.language)
        .bind(Json(&filters.equal))
        .bind(&slots)
        .bind(&least)
        .bind(&most)
        .fetch_one(&mut **db)
        .await?;
    let rows = sqlx::query_as(chosen(
        scope,
        rows!(concat!(
            filtered!(),
            " order by case when $12 is not null and not $13 then nullif(d.document -> $12, 'null') end asc nulls last,
                       case when $12 is not null and $13 then nullif(d.document -> $12, 'null') end desc nulls last,
                       l.first_published_at desc, l.entry_id desc
              limit $14 offset $15"
        )),
    ));
    let rows = rows
        .bind(db.project)
        .bind(&scope.environments)
        .bind(scope.preview)
        .bind(place.main)
        .bind(&scope.sharing)
        .bind(of)
        .bind(place.language)
        .bind(Json(&filters.equal))
        .bind(&slots)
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
/// `any` finds the few entries with this address by the index, before the shared one is worked out for each.
pub async fn one(
    db: &mut ProjectDb,
    place: &Place<'_>,
    of: TypeId,
    id: Option<Uuid>,
    slug: Option<&str>,
) -> Result<Option<Row>, Error> {
    let row = sqlx::query_as(chosen(
        place.scope,
        rows!(concat!(
            "where l.type_id = $6 and l.language = $7 and ($8::uuid is null or l.entry_id = $8)
             and ($9::text is null or (l.entry_id = any(array(
                 select a.entry_id from live a where a.type_id = $6 and a.language in ($4, $7) and a.slug = $9
             )) and ",
            address!(),
            " = $9)) order by l.published_at desc, l.entry_id desc limit 1"
        )),
    ));
    Ok(row
        .bind(db.project)
        .bind(&place.scope.environments)
        .bind(place.scope.preview)
        .bind(place.main)
        .bind(&place.scope.sharing)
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
            "where l.entry_id = any($7) and (l.language = $6 or (l.language = $4 and not exists (
                 select 1 from live o where o.entry_id = l.entry_id and o.language = $6)))"
        ),
    ));
    Ok(rows
        .bind(db.project)
        .bind(&place.scope.environments)
        .bind(place.scope.preview)
        .bind(place.main)
        .bind(&place.scope.sharing)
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

/// Documents are opened a few at a time, because each can be large.
const NAMING_AT_ONCE: i64 = 25;
/// ponytail: a file is not found when this many pages name it only where websites may not see it.
pub const MOST_NAMING_PAGES: i64 = 40;

/// Documents that name this file. Some of them name it only in a private or a hidden field.
pub async fn naming(
    db: &mut ProjectDb,
    scope: &Scope,
    main: &str,
    file: Uuid,
    page: i64,
) -> Result<Vec<(String, Json<Stored>)>, Error> {
    let rows = sqlx::query_as(chosen(
        scope,
        (
            concat!(
                "with live as not materialized (",
                published!(),
                " and $3::uuid is null and p.entry_id in (select entry_id from published_media where project_id = $1 and media_id = $6)) ",
                "select t.key, case when l.language = $4 then l.document
                        else l.document - array(select jsonb_array_elements_text($5 -> t.key -> 'shared')) end
                 from live l join content_types t on t.project_id = $1 and t.id = l.type_id
                 order by l.published_at desc, l.entry_id, l.language limit $7 offset $8"
            ),
            concat!(
                "with live as not materialized (",
                drafts!(),
                ") select t.key, case when l.language = $4 then l.document
                        else l.document - array(select jsonb_array_elements_text($5 -> t.key -> 'shared')) end
                 from live l join content_types t on t.project_id = $1 and t.id = l.type_id
                 where l.entry_id in (select entry_id from published_media where project_id = $1 and media_id = $6
                                      union all select entry_id from entry_media where project_id = $1 and media_id = $6)
                 order by l.published_at desc, l.entry_id, l.language limit $7 offset $8"
            ),
        ),
    ));
    Ok(rows
        .bind(db.project)
        .bind(&scope.environments)
        .bind(scope.preview)
        .bind(main)
        .bind(&scope.sharing)
        .bind(file)
        .bind(NAMING_AT_ONCE)
        .bind(page * NAMING_AT_ONCE)
        .fetch_all(&mut **db)
        .await?)
}
