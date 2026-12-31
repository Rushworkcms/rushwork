//! Everything the database knows about languages, types and fields.

use std::collections::BTreeMap;

use sqlx::types::Json;
use time::OffsetDateTime;

use super::{
    convert::Earlier,
    dto::{ContentType, Field, Language, TypeKind},
    settings::Settings,
    shape::{Schema, Shape},
    stored::{self, TypeCopy},
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EnvironmentId, FieldId, ReleaseId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
};

const MAIN: &str = "en";
pub const MOST_TYPES: usize = 100;
pub const MOST_FIELDS: usize = 60;
pub const MOST_LANGUAGES: usize = 30;
/// The database refuses to delete newer ones.
const KEPT_VERSIONS: i32 = 200;

/// Two changes to the types of a project at the same moment could each be right, and wrong together.
pub async fn lock(db: &mut ProjectDb) -> Result<(), Error> {
    sqlx::query("select pg_advisory_xact_lock(hashtextextended('content types ' || $1::text, 0))")
        .bind(db.project)
        .execute(&mut **db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct FieldRow {
    type_id: TypeId,
    id: FieldId,
    key: String,
    slot: String,
    earlier: Json<Vec<Earlier>>,
    name: String,
    help: String,
    shape: Json<Shape>,
    required: bool,
    localized: bool,
    settings: Json<Settings>,
    retired_at: Option<OffsetDateTime>,
}

pub async fn schema(db: &mut ProjectDb) -> Result<Schema, Error> {
    let types = sqlx::query_as(
        "select t.id, t.kind, t.key, t.name, t.plural, t.description, t.preview_path, t.needs_review,
                (select count(*) from entries e where e.project_id = t.project_id and e.type_id = t.id and e.deleted_at is null) as entries,
                t.version, t.changed_at, t.archived_at
         from content_types t where t.project_id = $1",
    );
    let types = types.bind(db.project).fetch_all(&mut **db).await?;
    with_fields(db, types).await
}

/// The types that websites of this environment get. Those of development are the newest, all others wait for a release.
pub async fn schema_in(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    kind: EnvironmentKind,
) -> Result<Schema, Error> {
    if kind == EnvironmentKind::Development {
        return schema(db).await;
    }
    released(db, environment).await
}

/// Like `schema_in`, without the number of entries, which the delivery role cannot count.
pub async fn delivered_schema(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    kind: EnvironmentKind,
) -> Result<Schema, Error> {
    if kind != EnvironmentKind::Development {
        return released(db, environment).await;
    }
    let types = sqlx::query_as(
        "select id, kind, key, name, plural, description, preview_path, needs_review, 0::bigint as entries, version, changed_at, archived_at
         from content_types where project_id = $1",
    );
    let types = types.bind(db.project).fetch_all(&mut **db).await?;
    with_fields(db, types).await
}

/// The types of the last release. None before the first one.
async fn released(db: &mut ProjectDb, environment: EnvironmentId) -> Result<Schema, Error> {
    let types: Option<Json<Vec<TypeCopy>>> = sqlx::query_scalar(
        "select types from environment_types where project_id = $1 and environment_id = $2 order by number desc limit 1",
    )
    .bind(db.project)
    .bind(environment)
    .fetch_optional(&mut **db)
    .await?;
    Ok(by_key(types.map(|types| types.0).unwrap_or_default()))
}

/// The types that a release brought, and those before it.
pub async fn around(db: &mut ProjectDb, release: ReleaseId) -> Result<(Schema, Schema), Error> {
    let types: Vec<Json<Vec<TypeCopy>>> = sqlx::query_scalar(
        "select o.types from environment_types t
         join environment_types o on o.project_id = t.project_id and o.environment_id = t.environment_id
              and o.number in (t.number, t.number - 1)
         where t.project_id = $1 and t.release_id = $2 order by o.number desc",
    )
    .bind(db.project)
    .bind(release)
    .fetch_all(&mut **db)
    .await?;
    let mut types = types.into_iter().map(|types| by_key(types.0));
    Ok((
        types.next().unwrap_or_default(),
        types.next().unwrap_or_default(),
    ))
}

fn by_key(types: Vec<TypeCopy>) -> Schema {
    let types = types.into_iter().map(ContentType::from);
    Schema(types.map(|of| (of.key.clone(), of)).collect())
}

/// Adds the next copy. The caller holds the environment, so two releases cannot take the same number.
pub async fn release(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    release: ReleaseId,
    by: UserId,
    types: &Schema,
) -> Result<(), Error> {
    let types: Vec<TypeCopy> = types.0.values().map(TypeCopy::from).collect();
    sqlx::query(
        "insert into environment_types (project_id, environment_id, number, types, released_by, release_id)
         select $1, $2, coalesce(max(number), 0) + 1, $3, $4, $5
         from environment_types where project_id = $1 and environment_id = $2",
    )
    .bind(db.project)
    .bind(environment)
    .bind(Json(types))
    .bind(by)
    .bind(release)
    .execute(&mut **db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct TypeRow {
    id: TypeId,
    kind: TypeKind,
    key: String,
    name: String,
    plural: Option<String>,
    description: String,
    preview_path: Option<String>,
    needs_review: bool,
    entries: i64,
    version: i32,
    changed_at: Option<OffsetDateTime>,
    archived_at: Option<OffsetDateTime>,
}

async fn with_fields(db: &mut ProjectDb, types: Vec<TypeRow>) -> Result<Schema, Error> {
    let rows: Vec<FieldRow> = sqlx::query_as(
        "select type_id, id, key, slot, earlier, name, help, shape, required, localized, settings, retired_at
         from content_fields where project_id = $1 order by position, id",
    )
    .bind(db.project)
    .fetch_all(&mut **db)
    .await?;
    let mut types: BTreeMap<String, ContentType> = types
        .into_iter()
        .map(|row| {
            let found = ContentType {
                id: row.id,
                kind: row.kind,
                key: row.key.clone(),
                name: row.name,
                plural: row.plural,
                description: row.description,
                preview_path: row.preview_path,
                needs_review: row.needs_review,
                fields: Vec::new(),
                entries: row.entries,
                version: row.version,
                changed_at: row.changed_at,
                archived_at: row.archived_at,
            };
            (row.key, found)
        })
        .collect();
    for row in rows {
        if let Some(of) = types.values_mut().find(|of| of.id == row.type_id) {
            of.fields.push(Field {
                id: row.id,
                key: row.key,
                slot: row.slot,
                earlier: row.earlier.0,
                name: row.name,
                help: row.help,
                shape: row.shape.0,
                required: row.required,
                localized: row.localized,
                settings: row.settings.0,
                retired_at: row.retired_at,
            });
        }
    }
    Ok(Schema(types))
}

pub struct NewType<'a> {
    pub kind: TypeKind,
    pub key: &'a str,
    pub name: &'a str,
    pub plural: Option<&'a str>,
    pub description: &'a str,
    pub needs_review: bool,
}

pub async fn add(db: &mut ProjectDb, new: NewType<'_>, by: UserId) -> Result<TypeId, Error> {
    let id = TypeId::new();
    sqlx::query(
        "insert into content_types (project_id, id, kind, key, name, plural, description, needs_review, changed_at, changed_by)
         values ($1, $2, $3, $4, $5, $6, $7, $8, now(), $9)",
    )
    .bind(db.project)
    .bind(id)
    .bind(new.kind)
    .bind(new.key)
    .bind(new.name)
    .bind(new.plural)
    .bind(new.description)
    .bind(new.needs_review)
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(id)
}

/// Keeps what the fields are now as the next version. Without a difference there is none.
/// The caller holds `lock`, so two changes cannot take the same number. Returns the number of a new version.
pub async fn keep_version(
    db: &mut ProjectDb,
    id: TypeId,
    by: UserId,
) -> Result<Option<i32>, Error> {
    let number = sqlx::query_scalar(
        "with fields as (
             select jsonb_build_object('fields', coalesce(jsonb_agg(jsonb_build_object(
                 'id', f.id, 'key', f.key, 'slot', f.slot, 'earlier', f.earlier, 'name', f.name, 'help', f.help, 'shape', f.shape,
                 'settings', f.settings, 'required', f.required, 'localized', f.localized, 'retired_at', f.retired_at)
                 order by f.position, f.id), '[]')) as definition
             from content_fields f where f.project_id = $1 and f.type_id = $2
         ), next as (
             update content_types t set version = t.version + 1, changed_at = now(), changed_by = $3
             from fields where t.project_id = $1 and t.id = $2 and not exists (
                 select 1 from type_versions v where v.project_id = $1 and v.type_id = $2
                 and v.number = t.version and v.definition = fields.definition)
             returning t.version
         )
         insert into type_versions (project_id, type_id, number, definition, hash, published_by)
         select $1, $2, next.version, fields.definition, sha256(convert_to(fields.definition::text, 'UTF8')), $3 from next, fields returning number",
    )
    .bind(db.project)
    .bind(id)
    .bind(by)
    .fetch_optional(&mut **db)
    .await?;
    sqlx::query(
        "delete from type_versions v using content_types t
         where v.project_id = $1 and v.type_id = $2 and t.project_id = $1 and t.id = $2 and v.number <= t.version - $3",
    )
    .bind(db.project)
    .bind(id)
    .bind(KEPT_VERSIONS)
    .execute(&mut **db)
    .await?;
    Ok(number)
}

/// Approvals of entries of these types no longer count, because the versions can show another value now.
pub async fn end_approvals(db: &mut ProjectDb, types: &[TypeId]) -> Result<(), Error> {
    sqlx::query(
        "update content_types set values_changed_in = values_changed_in + 1 where project_id = $1 and id = any($2)",
    )
    .bind(db.project)
    .bind(types.iter().map(|id| id.0).collect::<Vec<_>>())
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub struct Details<'a> {
    pub name: &'a str,
    pub plural: Option<&'a str>,
    pub description: &'a str,
    pub preview_path: Option<&'a str>,
    pub needs_review: bool,
}

pub async fn change(
    db: &mut ProjectDb,
    id: TypeId,
    new: Details<'_>,
    by: UserId,
) -> Result<(), Error> {
    sqlx::query(
        "update content_types set name = $3, plural = $4, description = $5, preview_path = $6, needs_review = $7,
             changed_at = now(), changed_by = $8
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(new.name)
    .bind(new.plural)
    .bind(new.description)
    .bind(new.preview_path)
    .bind(new.needs_review)
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Returns false when it was in that state already.
pub async fn archive(
    db: &mut ProjectDb,
    id: TypeId,
    archived: bool,
    by: UserId,
) -> Result<bool, Error> {
    let done = sqlx::query(
        "update content_types set archived_at = case when $3 then now() end, changed_at = now(), changed_by = $4
         where project_id = $1 and id = $2 and (archived_at is not null) <> $3",
    )
    .bind(db.project)
    .bind(id)
    .bind(archived)
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Returns false when it has entries, also deleted ones that can still come back.
pub async fn delete(db: &mut ProjectDb, id: TypeId) -> Result<bool, Error> {
    let gone = sqlx::query(
        "delete from content_types t where t.project_id = $1 and t.id = $2
         and not exists (select 1 from entries e where e.project_id = t.project_id and e.type_id = t.id)",
    )
    .bind(db.project)
    .bind(id)
    .execute(&mut **db)
    .await?;
    Ok(gone.rows_affected() == 1)
}

pub struct FieldValues<'a> {
    pub name: &'a str,
    pub help: &'a str,
    pub shape: &'a Shape,
    pub required: bool,
    pub localized: bool,
    pub settings: &'a Settings,
}

/// Goes below the others.
pub async fn add_field(
    db: &mut ProjectDb,
    of: &ContentType,
    key: &str,
    values: FieldValues<'_>,
) -> Result<FieldId, Error> {
    let id = FieldId::new();
    sqlx::query(
        "insert into content_fields (project_id, id, type_id, key, slot, name, help, shape, required, localized, settings, position)
         select $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, coalesce(max(position) + 1, 0)
         from content_fields where project_id = $1 and type_id = $3",
    )
    .bind(db.project)
    .bind(id)
    .bind(of.id)
    .bind(key)
    .bind(stored::free_slot(of, key))
    .bind(values.name)
    .bind(values.help)
    .bind(Json(values.shape))
    .bind(values.required)
    .bind(values.localized)
    .bind(Json(values.settings))
    .execute(&mut **db)
    .await?;
    Ok(id)
}

pub async fn change_field(
    db: &mut ProjectDb,
    id: FieldId,
    values: FieldValues<'_>,
) -> Result<(), Error> {
    sqlx::query(
        "update content_fields set name = $3, help = $4, shape = $5, required = $6, localized = $7, settings = $8
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(values.name)
    .bind(values.help)
    .bind(Json(values.shape))
    .bind(values.required)
    .bind(values.localized)
    .bind(Json(values.settings))
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Returns false when it was in that state already.
pub async fn retire_field(db: &mut ProjectDb, id: FieldId, retired: bool) -> Result<bool, Error> {
    let done = sqlx::query(
        "update content_fields set retired_at = case when $3 then now() end
         where project_id = $1 and id = $2 and (retired_at is not null) <> $3",
    )
    .bind(db.project)
    .bind(id)
    .bind(retired)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn order(db: &mut ProjectDb, of: TypeId, fields: &[FieldId]) -> Result<(), Error> {
    sqlx::query(
        "update content_fields f set position = o.place::integer
         from unnest($3::uuid[]) with ordinality as o (id, place)
         where f.project_id = $1 and f.type_id = $2 and f.id = o.id",
    )
    .bind(db.project)
    .bind(of)
    .bind(fields.iter().map(|id| id.0).collect::<Vec<_>>())
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn languages(db: &mut ProjectDb) -> Result<Vec<Language>, Error> {
    let languages = sqlx::query_as(
        "select l.code, l.main,
                (select count(*) from entry_languages e where e.project_id = l.project_id and e.language = l.code) as entries
         from languages l where l.project_id = $1 order by l.main desc, l.code",
    );
    Ok(languages.bind(db.project).fetch_all(&mut **db).await?)
}

/// `None` for a language the project does not have.
pub async fn is_main(db: &mut ProjectDb, code: &str) -> Result<Option<bool>, Error> {
    let main = sqlx::query_scalar("select main from languages where project_id = $1 and code = $2");
    Ok(main
        .bind(db.project)
        .bind(code)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn add_starting_language(db: &mut ProjectDb) -> Result<(), Error> {
    add_language(db, MAIN, true).await.map(|_| ())
}

/// Returns false when the project has it already.
pub async fn add_language(db: &mut ProjectDb, code: &str, main: bool) -> Result<bool, Error> {
    let added = sqlx::query(
        "insert into languages (project_id, code, main) values ($1, $2, $3) on conflict do nothing",
    )
    .bind(db.project)
    .bind(code)
    .bind(main)
    .execute(&mut **db)
    .await?;
    Ok(added.rows_affected() == 1)
}

/// Returns false when something is written in it.
pub async fn remove_language(db: &mut ProjectDb, code: &str) -> Result<bool, Error> {
    let gone = sqlx::query(
        "delete from languages l where l.project_id = $1 and l.code = $2
         and not exists (select 1 from entry_languages e where e.project_id = l.project_id and e.language = l.code)",
    )
    .bind(db.project)
    .bind(code)
    .execute(&mut **db)
    .await?;
    Ok(gone.rows_affected() == 1)
}

pub async fn has_entries(db: &mut ProjectDb) -> Result<bool, Error> {
    let any = sqlx::query_scalar("select exists (select 1 from entries where project_id = $1)");
    Ok(any.bind(db.project).fetch_one(&mut **db).await?)
}
