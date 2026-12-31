//! Everything the database knows about drafts and versions of types.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::types::Json;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    changes::{self, DraftField},
    dto::{ContentType, TypeKind},
    jobs::store::Work,
    settings::Settings,
    shape::{Schema, Shape},
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EnvironmentId, FieldId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
};

/// A draft in the list of types.
#[derive(Serialize, ToSchema)]
pub struct DraftNote {
    pub type_id: TypeId,
    pub revision: i32,
    /// How many fields differ from the newest version. Another order counts as one more.
    pub changes: usize,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub changed_at: OffsetDateTime,
    pub changed_by: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Definition {
    pub fields: Vec<DraftField>,
}

#[derive(sqlx::FromRow)]
pub struct Draft {
    pub type_id: TypeId,
    pub definition: Json<Definition>,
    pub based_on: i32,
    pub revision: i32,
    pub changed_at: OffsetDateTime,
    pub changed_by: Option<String>,
}

pub async fn read(db: &mut ProjectDb, of: TypeId) -> Result<Option<Draft>, Error> {
    let draft = sqlx::query_as(
        "select d.type_id, d.definition, d.based_on, d.revision, d.changed_at, a.name as changed_by
         from type_drafts d left join actors a on a.id = d.changed_by where d.project_id = $1 and d.type_id = $2",
    );
    Ok(draft
        .bind(db.project)
        .bind(of)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn notes(db: &mut ProjectDb, schema: &Schema) -> Result<Vec<DraftNote>, Error> {
    let drafts: Vec<Draft> = sqlx::query_as(
        "select d.type_id, d.definition, d.based_on, d.revision, d.changed_at, a.name as changed_by
         from type_drafts d left join actors a on a.id = d.changed_by where d.project_id = $1",
    )
    .bind(db.project)
    .fetch_all(&mut **db)
    .await?;
    let notes = drafts.into_iter().filter_map(|draft| {
        let of = schema.by_id(draft.type_id)?;
        let fields = &draft.definition.fields;
        let (notes, moved) = changes::between(fields, &changes::fields_of(of));
        Some(DraftNote {
            type_id: draft.type_id,
            revision: draft.revision,
            changes: notes.len() + usize::from(moved),
            changed_at: draft.changed_at,
            changed_by: draft.changed_by,
        })
    });
    Ok(notes.collect())
}

pub async fn exists(db: &mut ProjectDb, of: TypeId) -> Result<bool, Error> {
    let any = sqlx::query_scalar(
        "select exists (select 1 from type_drafts where project_id = $1 and type_id = $2)",
    );
    Ok(any.bind(db.project).bind(of).fetch_one(&mut **db).await?)
}

/// `revision` is the one that the person changed, or 0 for the first save. `None` when another one is there by now.
pub async fn save(
    db: &mut ProjectDb,
    of: &ContentType,
    revision: i32,
    fields: Vec<DraftField>,
    by: UserId,
) -> Result<Option<i32>, Error> {
    let query = if revision == 0 {
        "insert into type_drafts (project_id, type_id, definition, based_on, changed_by) values ($1, $2, $3, $4, $6)
         on conflict do nothing returning revision + $5"
    } else {
        "update type_drafts set definition = $3, based_on = $4, revision = revision + 1, changed_at = now(), changed_by = $6
         where project_id = $1 and type_id = $2 and revision = $5 returning revision"
    };
    Ok(sqlx::query_scalar(query)
        .bind(db.project)
        .bind(of.id)
        .bind(Json(Definition { fields }))
        .bind(of.version)
        .bind(revision)
        .bind(by)
        .fetch_optional(&mut **db)
        .await?)
}

/// Without a revision it goes whatever it is. Returns false when there was none like that.
pub async fn discard(db: &mut ProjectDb, of: TypeId, revision: Option<i32>) -> Result<bool, Error> {
    let gone = sqlx::query(
        "delete from type_drafts where project_id = $1 and type_id = $2 and ($3::integer is null or revision = $3)",
    )
    .bind(db.project)
    .bind(of)
    .bind(revision)
    .execute(&mut **db)
    .await?;
    Ok(gone.rows_affected() == 1)
}

/// Makes the fields of the type what the draft says. `of` is the type as `changes::prepare` left it.
pub async fn write_fields(db: &mut ProjectDb, of: &ContentType) -> Result<(), Error> {
    let fields = of.fields.iter().enumerate().map(|(position, field)| {
        json!({
            "id": field.id, "key": field.key, "slot": field.slot, "earlier": field.earlier, "name": field.name, "help": field.help,
            "shape": field.shape, "required": field.required, "localized": field.localized,
            "settings": field.settings, "position": position, "retired": !field.active(),
        })
    });
    let fields = Value::Array(fields.collect());
    // In one statement, so that two fields can swap their keys.
    sqlx::query(
        "update content_fields f set key = n.key, slot = n.slot, earlier = n.earlier, name = n.name, help = n.help, shape = n.shape, required = n.required,
             localized = n.localized, settings = n.settings, position = n.position,
             retired_at = case when n.retired then coalesce(f.retired_at, now()) end
         from jsonb_to_recordset($3) as n(id uuid, key text, slot text, earlier jsonb, name text, help text, shape jsonb, required boolean,
              localized boolean, settings jsonb, position integer, retired boolean)
         where f.project_id = $1 and f.type_id = $2 and f.id = n.id",
    )
    .bind(db.project)
    .bind(of.id)
    .bind(&fields)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "insert into content_fields (project_id, id, type_id, key, slot, name, help, shape, required, localized, settings, position, retired_at)
         select $1, n.id, $2, n.key, n.slot, n.name, n.help, n.shape, n.required, n.localized, n.settings, n.position,
                case when n.retired then now() end
         from jsonb_to_recordset($3) as n(id uuid, key text, slot text, name text, help text, shape jsonb, required boolean,
              localized boolean, settings jsonb, position integer, retired boolean)
         where not exists (select 1 from content_fields f where f.project_id = $1 and f.id = n.id)",
    )
    .bind(db.project)
    .bind(of.id)
    .bind(&fields)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// A field as `types::keep_version` keeps it.
#[derive(Deserialize)]
struct KeptField {
    id: FieldId,
    key: String,
    name: String,
    help: String,
    shape: Shape,
    required: bool,
    localized: bool,
    #[serde(default)]
    settings: Settings,
    retired_at: Option<String>,
}

#[derive(Deserialize)]
struct Kept {
    fields: Vec<KeptField>,
}

impl From<Kept> for Vec<DraftField> {
    fn from(kept: Kept) -> Self {
        let fields = kept.fields.into_iter().map(|field| DraftField {
            id: field.id,
            key: field.key,
            name: field.name,
            help: field.help,
            shape: field.shape,
            required: field.required,
            localized: field.localized,
            settings: field.settings,
            retired: field.retired_at.is_some(),
        });
        fields.collect()
    }
}

pub struct Version {
    pub number: i32,
    pub fields: Vec<DraftField>,
    pub published_at: OffsetDateTime,
    pub published_by: Option<String>,
}

type VersionRow = (i32, Json<Kept>, OffsetDateTime, Option<String>);

fn version((number, kept, published_at, published_by): VersionRow) -> Version {
    Version {
        number,
        fields: kept.0.into(),
        published_at,
        published_by,
    }
}

pub const VERSIONS_PER_PAGE: usize = 50;

/// The newest first, and one more than a page, to compare the last one with.
pub async fn versions(
    db: &mut ProjectDb,
    of: TypeId,
    before: Option<i32>,
) -> Result<Vec<Version>, Error> {
    let rows: Vec<VersionRow> = sqlx::query_as(
        "select v.number, v.definition, v.published_at, a.name from type_versions v left join actors a on a.id = v.published_by
         where v.project_id = $1 and v.type_id = $2 and ($3::integer is null or v.number < $3)
         order by v.number desc limit $4",
    )
    .bind(db.project)
    .bind(of)
    .bind(before)
    .bind(i64::try_from(VERSIONS_PER_PAGE + 1).unwrap_or(i64::MAX))
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().map(version).collect())
}

pub async fn one_version(
    db: &mut ProjectDb,
    of: TypeId,
    number: i32,
) -> Result<Option<Version>, Error> {
    let row: Option<VersionRow> = sqlx::query_as(
        "select v.number, v.definition, v.published_at, a.name from type_versions v left join actors a on a.id = v.published_by
         where v.project_id = $1 and v.type_id = $2 and v.number = $3",
    )
    .bind(db.project)
    .bind(of)
    .bind(number)
    .fetch_optional(&mut **db)
    .await?;
    Ok(row.map(version))
}

/// The version that websites of an environment get.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct InEnvironment {
    pub environment: EnvironmentKind,
    /// 0 when it was released before versions had numbers.
    pub version: i32,
}

pub async fn in_environments(
    db: &mut ProjectDb,
    of: &ContentType,
) -> Result<Vec<InEnvironment>, Error> {
    let mut all = vec![InEnvironment {
        environment: EnvironmentKind::Development,
        version: of.version,
    }];
    let released: Vec<InEnvironment> = sqlx::query_as(
        "select e.kind as environment, coalesce((t.value ->> 'version')::integer, 0) as version
         from environments e
         cross join lateral (select c.types from environment_types c where c.project_id = e.project_id and c.environment_id = e.id
                             order by c.number desc limit 1) c
         cross join lateral jsonb_array_elements(c.types) t
         where e.project_id = $1 and e.kind <> 'development' and e.archived_at is null and t.value ->> 'id' = $2::text
         order by e.kind desc",
    )
    .bind(db.project)
    .bind(of.id.0)
    .fetch_all(&mut **db)
    .await?;
    all.extend(released);
    Ok(all)
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct WebsiteUse {
    #[schema(example = "www.example.com")]
    pub host: String,
    /// What it reads.
    pub environment: EnvironmentKind,
}

pub async fn websites(db: &mut ProjectDb) -> Result<Vec<WebsiteUse>, Error> {
    let websites = sqlx::query_as(
        "select w.host, e.kind as environment from websites w
         join environments e on e.project_id = w.project_id and e.id = w.environment_id
         where w.project_id = $1 and w.state = 'verified' order by w.host",
    );
    Ok(websites.bind(db.project).fetch_all(&mut **db).await?)
}

/// API keys that work, with the environment each one reads. They say nothing about who holds them.
pub async fn keys(db: &mut ProjectDb, environment: Option<EnvironmentKind>) -> Result<i64, Error> {
    let keys = sqlx::query_scalar(
        "select count(*) from api_keys k
         join environments e on e.project_id = k.project_id and e.id = k.environment_id
         where k.project_id = $1 and k.revoked_at is null and (k.ends_at is null or k.ends_at > now())
           and ($2::text is null or e.kind = $2)",
    );
    Ok(keys
        .bind(db.project)
        .bind(environment)
        .fetch_one(&mut **db)
        .await?)
}

/// Apps that may read content.
pub async fn apps(db: &mut ProjectDb) -> Result<i64, Error> {
    let apps = sqlx::query_scalar(
        "select count(*) from apps where project_id = $1 and removed_at is null and 'content.read' = any (permissions)",
    );
    Ok(apps.bind(db.project).fetch_one(&mut **db).await?)
}

/// The newest version of one language of an entry.
#[derive(sqlx::FromRow)]
pub struct Written {
    pub entry_id: Uuid,
    pub language: String,
    pub main: bool,
    pub type_id: TypeId,
    pub title: Option<String>,
    pub document: Json<super::stored::Stored>,
}

/// Those after the last one that was read, in the order of the primary key.
pub async fn written(
    db: &mut ProjectDb,
    types: &[Uuid],
    after: Option<&(Uuid, String)>,
    count: i64,
) -> Result<Vec<Written>, Error> {
    let (entry, language) = after.map_or((Uuid::nil(), ""), |(entry, language)| {
        (*entry, language.as_str())
    });
    // PostgreSQL does not know how few they are. In a plain join it would open every version of the project on each call.
    let rows = sqlx::query_as(
        "with few as materialized (
             select l.entry_id, l.language, l.type_id, l.title, l.number from entry_languages l
             where l.project_id = $1 and l.type_id = any ($2) and (l.entry_id, l.language) > ($3, $4)
               and exists (select 1 from entries e where e.project_id = $1 and e.id = l.entry_id and e.deleted_at is null)
             order by l.entry_id, l.language limit $5)
         select f.entry_id, f.language, g.main, f.type_id, f.title, v.document
         from few f
         join languages g on g.project_id = $1 and g.code = f.language
         cross join lateral (
             select v.document from entry_versions v
             where v.project_id = $1 and v.entry_id = f.entry_id and v.language = f.language and v.number = f.number limit 1) v
         order by f.entry_id, f.language",
    );
    Ok(rows
        .bind(db.project)
        .bind(types)
        .bind(entry)
        .bind(language)
        .bind(count)
        .fetch_all(&mut **db)
        .await?)
}

/// Takes values that became private out of the copies that websites read, with the files that nothing else there names.
/// Those inside components are in other types, so the worker looks for them. Until then every answer leaves them out.
pub async fn take_out(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    of: &ContentType,
    slots: &[String],
) -> Result<Option<Work>, Error> {
    if slots.is_empty() || of.kind == TypeKind::Component {
        return Ok((!slots.is_empty()).then_some(Work::Clean(environment)));
    }
    sqlx::query(
        "with cleaned as (
             update published_documents p set document = p.document - $4::text[]
             where p.project_id = $1 and p.environment_id = $2 and p.type_id = $3 and p.document ?| $4::text[]
             returning p.entry_id, p.language, p.document
         )
         delete from published_media m using cleaned c
         where m.project_id = $1 and m.environment_id = $2 and m.entry_id = c.entry_id and m.language = c.language
           and position(m.media_id::text in c.document::text) = 0",
    )
    .bind(db.project)
    .bind(environment)
    .bind(of.id)
    .bind(slots)
    .execute(&mut **db)
    .await?;
    Ok(None)
}

/// Whether two entries point to the same one with this field.
pub async fn chosen_twice(db: &mut ProjectDb, field: FieldId) -> Result<bool, Error> {
    let twice = sqlx::query_scalar(
        "select exists (select 1 from entry_references where project_id = $1 and field_id = $2
                        group by language, target_id having count(*) > 1)",
    );
    Ok(twice
        .bind(db.project)
        .bind(field)
        .fetch_one(&mut **db)
        .await?)
}

/// Switches the rule for the entries that are there on or off. Two that break it were found before.
pub async fn hold_choices(db: &mut ProjectDb, of: &ContentType) -> Result<(), Error> {
    let fields = of.fields.iter();
    let fields = fields.filter(|field| matches!(field.shape, Shape::Reference { .. }));
    let (fields, once): (Vec<Uuid>, Vec<bool>) =
        fields.map(|field| (field.id.0, field.shape.once())).unzip();
    sqlx::query(
        "update entry_references r set once = f.once from unnest($2::uuid[], $3::boolean[]) f (id, once)
         where r.project_id = $1 and r.field_id = f.id and r.once <> f.once",
    )
    .bind(db.project)
    .bind(fields)
    .bind(once)
    .execute(&mut **db)
    .await?;
    Ok(())
}
