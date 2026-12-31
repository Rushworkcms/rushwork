use std::collections::BTreeSet;

use axum::{
    Json,
    extract::{FromRequestParts, Query, RawPathParams, State},
    http::{StatusCode, request::Parts},
};
use serde_json::Map;
use uuid::Uuid;

use super::{
    builder, changes,
    document::{self, Checked, Problem, Purpose},
    drafts,
    dto::{
        AddField, AddLanguage, AddType, ChangeField, ChangeType, CheckEntry, ContentType,
        ContentTypes, CreateEntry, Document, DocumentQuery, Entries, EntriesQuery, Entry, Field,
        Languages, Order, Problems, SaveDocument, SchemaQuery, TypeKind, TypesQuery, Versions,
        VersionsQuery,
    },
    entries::{self, NewVersion, Saved},
    json_schema,
    kinds::{self, FieldKinds},
    plans, preview, publishing, reviews,
    settings::{self as field_settings, Settings},
    shape::{self, Schema, Shape},
    stored::Stored,
    types::{self, Details, FieldValues, NewType},
    values,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::{HOUR, MINUTE},
    modules::{
        audit::Action,
        auth::domain::{fields, ids::UserId},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{EntryId, FieldId, TypeId},
            permission::Permission,
            settings,
        },
        webhooks::{self, dto::Event, store::Data},
        websites::{dto::EnvironmentKind, handlers::open_environment},
    },
    workers::outbox::{self, Task},
};

/// One sentence that may be missing.
pub fn sentence(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.chars().count() > 160 {
        return Err("too_long");
    }
    document::writable(text, false)
        .then(|| text.to_owned())
        .ok_or("invalid_name")
}

pub(super) async fn may_see_types(access: &ProjectAccess) -> Result<(), Error> {
    if access.has(Permission::TypesManage) {
        return Ok(());
    }
    access.may(Permission::ContentRead).await
}

fn by_id(schema: Schema, id: TypeId) -> Result<ContentType, Error> {
    let found = schema.0.into_values().find(|found| found.id == id);
    found.ok_or(Error::NotFound)
}

/// Missing and empty both mean that there is none.
fn plural(text: Option<&str>) -> Result<Option<String>, &'static str> {
    let text = text.map(str::trim).filter(|text| !text.is_empty());
    text.map(fields::name).transpose()
}

/// The type as it is now, for the answer of every change.
pub(super) async fn done(mut db: ProjectDb, id: TypeId) -> Result<Json<ContentType>, Error> {
    let found = by_id(types::schema(&mut db).await?, id)?;
    db.commit().await?;
    Ok(Json(found))
}

/// The content types and components of a project, with their fields.
///
/// Everyone in the project can read it.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types", tag = "Content types", params(("project" = String, Path), TypesQuery), responses(
    (status = 200, body = ContentTypes),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived`")
))]
pub async fn list_types(
    access: ProjectAccess,
    Query(query): Query<TypesQuery>,
) -> Result<Json<ContentTypes>, Error> {
    may_see_types(&access).await?;
    let mut db = access.db().await?;
    let schema = match query.environment {
        Some(kind) => {
            let environment = open_environment(&mut db, kind).await?;
            types::schema_in(&mut db, environment, kind).await?
        }
        None => types::schema(&mut db).await?,
    };
    let drafts = if query.environment.is_none() && access.has(Permission::TypesManage) {
        drafts::notes(&mut db, &schema).await?
    } else {
        Vec::new()
    };
    let mut types: Vec<_> = schema.0.into_values().collect();
    types.sort_by_cached_key(|found| found.name.to_lowercase());
    Ok(Json(ContentTypes { types, drafts }))
}

/// Add a content type or a component. It starts without fields.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types", tag = "Content types", params(("project" = String, Path)), request_body = AddType, responses(
    (status = 201, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`too_many` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn add_type(
    access: ProjectAccess,
    Json(input): Json<AddType>,
) -> Result<(StatusCode, Json<ContentType>), Error> {
    access.may_change(Permission::TypesManage).await?;
    let mut form = Form::default();
    let key = form.read("key", shape::type_key(&input.key));
    let name = form.read("name", fields::name(&input.name));
    let plural = form.read("plural", plural(input.plural.as_deref()));
    let description = form.read("description", sentence(&input.description));
    let (Some(key), Some(name), Some(plural), Some(description)) = (key, name, plural, description)
    else {
        return Err(form.refuse());
    };
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    if schema.get(&key).is_some() {
        return Err(Error::InvalidFields(vec![("key", "taken")]));
    }
    let model = input.copy_of.map(|id| {
        let model = schema.by_id(id);
        model.ok_or_else(|| Error::InvalidFields(vec![("copy_of", "unknown")]))
    });
    let model = model.transpose()?;
    if schema.0.len() >= types::MOST_TYPES {
        return Err(Error::Conflict(
            "too_many",
            "A project can have at most 100 types and components.",
        ));
    }
    // Components are part of an entry, so nobody reviews them by themselves.
    let needs_review =
        input.kind != TypeKind::Component && settings::content(&mut db).await?.needs_review;
    let new = NewType {
        kind: input.kind,
        key: &key,
        name: &name,
        plural: plural.as_deref(),
        description: &description,
        needs_review,
    };
    let id = types::add(&mut db, new, access.user()).await?;
    access
        .record(&mut db, Action::TypeCreated, ("type", id.0))
        .await?;
    if let Some(model) = model {
        let made = by_id(types::schema(&mut db).await?, id)?;
        builder::copy(&access, &mut db, model, &made).await?;
    }
    Ok((StatusCode::CREATED, done(db, id).await?))
}

/// Change the name, the description and the place on the website. The key stays, because websites use it.
///
/// Needs `types.manage`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/types/{type_id}", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), request_body = ChangeType, responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change_type(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Json(input): Json<ChangeType>,
) -> Result<Json<ContentType>, Error> {
    access.may_change(Permission::TypesManage).await?;
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let description = form.read("description", sentence(&input.description));
    let path = input.preview_path.as_deref().map(str::trim);
    let path = path.filter(|path| !path.is_empty());
    let path = form.read("preview_path", path.map(preview::path).transpose());
    let several = form.read("plural", plural(input.plural.as_deref()));
    let (Some(name), Some(several), Some(description), Some(path)) =
        (name, several, description, path)
    else {
        return Err(form.refuse());
    };
    let mut db = access.db_to_change().await?;
    let of = by_id(types::schema(&mut db).await?, id)?;
    let several = if input.plural.is_some() {
        several
    } else {
        of.plural
    };
    let new = Details {
        name: &name,
        plural: several.as_deref(),
        description: &description,
        preview_path: path.as_deref(),
        needs_review: input.needs_review,
    };
    types::change(&mut db, id, new, access.user()).await?;
    access
        .record(&mut db, Action::TypeChanged, ("type", id.0))
        .await?;
    done(db, id).await
}

/// The kinds of fields, with their rules and settings.
///
/// Needs `content.read` or `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/field-kinds", tag = "Content types", params(("project" = String, Path)), responses(
    (status = 200, body = FieldKinds),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn field_kinds(access: ProjectAccess) -> Result<Json<FieldKinds>, Error> {
    may_see_types(&access).await?;
    Ok(Json(kinds::all()))
}

/// What websites get of a type, as a JSON Schema (draft 2020-12). Private fields are not in it.
///
/// Needs `content.read` or `types.manage`. A draft needs `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types/{type_id}/schema", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), SchemaQuery), responses(
    (status = 200, body = Object, description = "The schema of `content` in an answer of the Delivery API"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "No such type, or it has no draft"),
    (status = 422, body = ErrorBody, description = "`draft` together with `environment`")
))]
pub async fn read_schema(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Query(query): Query<SchemaQuery>,
) -> Result<Json<serde_json::Value>, Error> {
    if query.draft {
        access.may(Permission::TypesManage).await?;
        if query.environment.is_some() {
            return Err(Error::InvalidFields(vec![("draft", "not_possible")]));
        }
    } else {
        may_see_types(&access).await?;
    }
    let mut db = access.db().await?;
    let schema = match query.environment {
        Some(kind) => {
            let environment = open_environment(&mut db, kind).await?;
            types::schema_in(&mut db, environment, kind).await?
        }
        None => types::schema(&mut db).await?,
    };
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    if query.draft {
        let draft = drafts::read(&mut db, id).await?.ok_or(Error::NotFound)?;
        let schema = changes::prepare(&schema, of, &draft.definition.fields).schema;
        let of = schema.by_id(id).ok_or(Error::NotFound)?;
        return Ok(Json(json_schema::of_type(&schema, of)));
    }
    Ok(Json(json_schema::of_type(&schema, of)))
}

/// Delete a type that nothing uses.
///
/// Needs `types.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/types/{type_id}", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 204, description = "Deleted"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`has_entries`, `in_use` or `project_archived`")
))]
pub async fn delete_type(access: ProjectAccess, Id(id): Id<TypeId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::TypesManage).await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let key = schema.0.values().find(|found| found.id == id);
    let key = key.ok_or(Error::NotFound)?.key.clone();
    if schema.uses(&key) {
        return Err(Error::Conflict(
            "in_use",
            "Another type has a field that uses it, perhaps a retired one.",
        ));
    }
    if !types::delete(&mut db, id).await? {
        return Err(Error::Conflict(
            "has_entries",
            "It still has entries. Deleted ones count until they are erased after 30 days.",
        ));
    }
    access
        .record(&mut db, Action::TypeDeleted, ("type", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

struct Read {
    key: Option<String>,
    name: Option<String>,
    help: Option<String>,
}

fn read_field(form: &mut Form, key: Option<&str>, name: &str, help: &str) -> Read {
    Read {
        key: key.and_then(|key| form.read("key", shape::key(key))),
        name: form.read("name", fields::name(name)),
        help: form.read("help", sentence(help)),
    }
}

/// Settings that need no other field. `None` when something is wrong with them.
fn read_settings(
    form: &mut Form,
    schema: &Schema,
    shape: &Shape,
    mut settings: Settings,
) -> Option<Settings> {
    let wrong = settings.check(schema, shape);
    let fine = wrong.is_empty();
    for (name, problem) in wrong {
        form.read(name, Err::<(), _>(problem));
    }
    fine.then_some(settings)
}

/// Everything that depends on the other fields and types.
fn fits(schema: &Schema, of: &ContentType, shape: &Shape) -> Result<(), &'static str> {
    shape.check(schema)?;
    let addresses = |field: &&super::dto::Field| matches!(field.shape, Shape::Slug {});
    if matches!(shape, Shape::Slug {})
        && (of.kind == TypeKind::Component || of.fields.iter().any(|field| addresses(&field)))
    {
        return Err("one_slug");
    }
    Ok(())
}

/// Add a field at the end. Entries that exist are empty there.
///
/// The type gets a new version at once. Needs `types.manage` and `types.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/fields", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), request_body = AddField, responses(
    (status = 201, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`draft_open`: publish or discard the draft first. `type_archived`. `too_many` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn add_field(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Json(input): Json<AddField>,
) -> Result<(StatusCode, Json<ContentType>), Error> {
    access.may_publish_types().await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.0.values().find(|found| found.id == id);
    let of = of.ok_or(Error::NotFound)?;
    builder::may_change_fields(&mut db, of).await?;
    if of.fields.len() >= types::MOST_FIELDS {
        return Err(Error::Conflict(
            "too_many",
            "A type can have at most 60 fields, retired ones included.",
        ));
    }
    let mut form = Form::default();
    let read = read_field(&mut form, Some(&input.key), &input.name, &input.help);
    let key = read.key.and_then(|key| {
        let used = of.fields.iter().find(|field| field.key == key);
        let free = match used {
            None => Ok(key),
            Some(field) if field.active() => Err("taken"),
            Some(_) => Err("retired"),
        };
        form.read("key", free)
    });
    let shape = form.read("shape", fits(&schema, of, &input.shape));
    let settings = read_settings(&mut form, &schema, &input.shape, input.settings);
    let (Some(key), Some(name), Some(help), Some(()), Some(settings)) =
        (key, read.name, read.help, shape, settings)
    else {
        return Err(form.refuse());
    };
    let component = of.kind == TypeKind::Component;
    let values = FieldValues {
        name: &name,
        help: &help,
        shape: &input.shape,
        required: input.required,
        // The field that holds the component decides for all of it.
        localized: input.localized && !component,
        settings: &settings,
    };
    let field = types::add_field(&mut db, of, &key, values).await?;
    fit_together(&mut db).await?;
    new_version(&access, &mut db, of).await?;
    access
        .record(&mut db, Action::FieldAdded, ("field", field.0))
        .await?;
    Ok((StatusCode::CREATED, done(db, id).await?))
}

/// What only all fields together can show.
async fn fit_together(db: &mut ProjectDb) -> Result<(), Error> {
    let schema = types::schema(db).await?;
    let nests = schema.nests_well();
    nests.map_err(|problem| Error::InvalidFields(vec![("shape", problem)]))?;
    let mut apart = schema.0.values().flat_map(field_settings::apart);
    if let Some((_, setting, problem)) = apart.next() {
        return Err(Error::InvalidFields(vec![(setting, problem)]));
    }
    let mut wrong = schema.0.values().flat_map(field_settings::conditions);
    match wrong.next() {
        Some((_, problem)) => Err(Error::InvalidFields(vec![("visible_when", problem)])),
        None => Ok(()),
    }
}

/// Keeps the changed type as its next version, and starts the work that its fields need.
async fn new_version(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    before: &ContentType,
) -> Result<(), Error> {
    let Some(number) = types::keep_version(db, before.id, access.user()).await? else {
        return Ok(());
    };
    let kind = EnvironmentKind::Development;
    let development = open_environment(db, kind).await?;
    let schema = types::schema(db).await?;
    let new = schema.by_id(before.id).ok_or(Error::Internal)?;
    let place = (development, kind);
    values::settle(db, place, Some(before), (new, number), access.user()).await?;
    Ok(())
}

/// The type of a field, and where in it the field is.
fn holder(schema: &Schema, id: FieldId) -> Result<(&ContentType, &super::dto::Field), Error> {
    schema
        .0
        .values()
        .find_map(|of| Some((of, of.fields.iter().find(|field| field.id == id)?)))
        .ok_or(Error::NotFound)
}

/// Change a field. Its key and its kind stay.
///
/// The type gets a new version at once. Needs `types.manage` and `types.publish`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/fields/{field_id}", tag = "Content types", params(("project" = String, Path), ("field_id" = FieldId, Path)), request_body = ChangeField, responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`draft_open`: publish or discard the draft first. `type_archived`. `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change_field(
    access: ProjectAccess,
    Id(id): Id<FieldId>,
    Json(input): Json<ChangeField>,
) -> Result<Json<ContentType>, Error> {
    access.may_publish_types().await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let (of, field) = holder(&schema, id)?;
    builder::may_change_fields(&mut db, of).await?;
    let component = of.kind == TypeKind::Component;
    let mut form = Form::default();
    let read = read_field(&mut form, None, &input.name, &input.help);
    let shape = if field.shape.may_become(&input.shape) {
        input.shape.check(&schema)
    } else {
        Err("other_kind")
    };
    let shape = form.read("shape", shape);
    let localized = input.localized && !component;
    // The values of other languages would be left over, or the shared one would be missing.
    let moves = localized != field.localized && of.entries > 0;
    let place = form.read("localized", if moves { Err("has_entries") } else { Ok(()) });
    let settings = input.settings.unwrap_or_else(|| field.settings.clone());
    let settings = read_settings(&mut form, &schema, &input.shape, settings);
    let (Some(name), Some(help), Some(()), Some(()), Some(settings)) =
        (read.name, read.help, shape, place, settings)
    else {
        return Err(form.refuse());
    };
    let values = FieldValues {
        name: &name,
        help: &help,
        shape: &input.shape,
        required: input.required,
        localized,
        settings: &settings,
    };
    types::change_field(&mut db, id, values).await?;
    fit_together(&mut db).await?;
    if input.shape.once() && !field.shape.once() && drafts::chosen_twice(&mut db, id).await? {
        return Err(Error::InvalidFields(vec![("shape", "chosen_twice")]));
    }
    let changed = types::schema(&mut db).await?;
    let changed = changed.by_id(of.id).ok_or(Error::Internal)?;
    drafts::hold_choices(&mut db, changed).await?;
    new_version(&access, &mut db, of).await?;
    access
        .record(&mut db, Action::FieldChanged, ("field", id.0))
        .await?;
    done(db, of.id).await
}

async fn set_retired(
    access: ProjectAccess,
    id: FieldId,
    retired: bool,
) -> Result<Json<ContentType>, Error> {
    access.may_publish_types().await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let (of, _) = holder(&schema, id)?;
    builder::may_change_fields(&mut db, of).await?;
    if types::retire_field(&mut db, id, retired).await? {
        let now = types::schema(&mut db).await?;
        if !now
            .0
            .values()
            .all(|of| field_settings::apart(of).is_empty())
        {
            return Err(Error::Conflict(
                "too_many",
                "Websites can filter by at most 15 fields of a type.",
            ));
        }
        let mut types = now.0.values();
        if types.any(|of| !field_settings::conditions(of).is_empty()) {
            return Err(Error::Conflict(
                "in_use",
                "A field is shown only when another one has a value, and that one would be missing.",
            ));
        }
        new_version(&access, &mut db, of).await?;
        let action = if retired {
            Action::FieldRetired
        } else {
            Action::FieldRestored
        };
        access.record(&mut db, action, ("field", id.0)).await?;
    }
    done(db, of.id).await
}

/// Hide a field from editors and websites. Its values are kept.
///
/// The type gets a new version at once. Needs `types.manage` and `types.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/fields/{field_id}/retire", tag = "Content types", params(("project" = String, Path), ("field_id" = FieldId, Path)), responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`draft_open`: publish or discard the draft first. `type_archived`. `project_archived`")
))]
pub async fn retire_field(
    access: ProjectAccess,
    Id(id): Id<FieldId>,
) -> Result<Json<ContentType>, Error> {
    set_retired(access, id, true).await
}

/// Bring a retired field back, with its values.
///
/// The type gets a new version at once. Needs `types.manage` and `types.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/fields/{field_id}/restore", tag = "Content types", params(("project" = String, Path), ("field_id" = FieldId, Path)), responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`draft_open`: publish or discard the draft first. `type_archived`. `project_archived`")
))]
pub async fn restore_field(
    access: ProjectAccess,
    Id(id): Id<FieldId>,
) -> Result<Json<ContentType>, Error> {
    set_retired(access, id, false).await
}

/// Put the fields into another order.
///
/// The type gets a new version at once. Needs `types.manage` and `types.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/order", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), request_body = Order, responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`draft_open`: publish or discard the draft first. `type_archived`. `changed_meanwhile`: a field is missing or new. Or `project_archived`")
))]
pub async fn order_fields(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Json(input): Json<Order>,
) -> Result<Json<ContentType>, Error> {
    access.may_publish_types().await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let of = by_id(types::schema(&mut db).await?, id)?;
    builder::may_change_fields(&mut db, &of).await?;
    let given: BTreeSet<Uuid> = input.fields.iter().map(|field| field.0).collect();
    let known: BTreeSet<Uuid> = of.fields.iter().map(|field| field.id.0).collect();
    if given != known || given.len() != input.fields.len() {
        return Err(changed_meanwhile());
    }
    types::order(&mut db, id, &input.fields).await?;
    types::keep_version(&mut db, id, access.user()).await?;
    done(db, id).await
}

pub(super) fn changed_meanwhile() -> Error {
    Error::Conflict(
        "changed_meanwhile",
        "Someone saved a newer version while you were working.",
    )
}

/// The languages of a project. The main one comes first.
///
/// Everyone in the project can read it.
#[utoipa::path(get, path = "/api/v1/projects/{project}/languages", tag = "Languages", params(("project" = String, Path)), responses(
    (status = 200, body = Languages),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list_languages(access: ProjectAccess) -> Result<Json<Languages>, Error> {
    may_see_types(&access).await?;
    all_languages(&access).await
}

async fn all_languages(access: &ProjectAccess) -> Result<Json<Languages>, Error> {
    let mut db = access.db().await?;
    Ok(Json(Languages {
        languages: types::languages(&mut db).await?,
    }))
}

fn language_code(text: &str) -> Result<String, &'static str> {
    let mut parts = text.trim().split('-');
    let letters = |part: &str| part.chars().all(|letter| letter.is_ascii_alphabetic());
    let first = parts.next().unwrap_or_default();
    if !(2..=3).contains(&first.len()) || !letters(first) {
        return Err("invalid_language");
    }
    let mut code = first.to_ascii_lowercase();
    let mut region = false;
    for (place, part) in parts.enumerate() {
        code.push('-');
        match part.len() {
            4 if letters(part) && place == 0 => {
                let (first, rest) = part.split_at(1);
                code.push_str(&first.to_ascii_uppercase());
                code.push_str(&rest.to_ascii_lowercase());
            }
            2 if letters(part) && !region => {
                region = true;
                code.push_str(&part.to_ascii_uppercase());
            }
            3 if part.chars().all(|digit| digit.is_ascii_digit()) && !region => {
                region = true;
                code.push_str(part);
            }
            _ => return Err("invalid_language"),
        }
    }
    Ok(code)
}

/// Add a language.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/languages", tag = "Languages", params(("project" = String, Path)), request_body = AddLanguage, responses(
    (status = 201, body = Languages),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`has_entries`: the main language can no longer change. `too_many` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn add_language(
    access: ProjectAccess,
    Json(input): Json<AddLanguage>,
) -> Result<(StatusCode, Json<Languages>), Error> {
    access.may_change(Permission::TypesManage).await?;
    let mut form = Form::default();
    let Some(code) = form.read("code", language_code(&input.code)) else {
        return Err(form.refuse());
    };
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let known = types::languages(&mut db).await?;
    if known.len() >= types::MOST_LANGUAGES {
        return Err(Error::Conflict(
            "too_many",
            "A project can have at most 30 languages.",
        ));
    }
    if input.main {
        if types::has_entries(&mut db).await? {
            return Err(Error::Conflict(
                "has_entries",
                "The main language can change only while the project has no entries.",
            ));
        }
        // The main language is replaced, together with one of the same name that was added before.
        for old in known.iter().filter(|old| old.main || old.code == code) {
            types::remove_language(&mut db, &old.code).await?;
        }
    }
    if !types::add_language(&mut db, &code, input.main).await? {
        return Err(Error::InvalidFields(vec![("code", "taken")]));
    }
    let project = db.project.0;
    access
        .record(&mut db, Action::LanguageAdded, ("project", project))
        .await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, all_languages(&access).await?))
}

/// The word at the end of the address.
pub struct Last(String);

impl FromRequestParts<App> for Last {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let params = RawPathParams::from_request_parts(parts, app).await;
        let params = params.map_err(|_| Error::NotFound)?;
        let (_, text) = params.iter().last().ok_or(Error::Internal)?;
        Ok(Self(text.to_owned()))
    }
}

/// Remove a language that nothing is written in.
///
/// Needs `types.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/languages/{language}", tag = "Languages", params(("project" = String, Path), ("language" = String, Path)), responses(
    (status = 200, body = Languages),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`main_language`, `has_entries` or `project_archived`")
))]
pub async fn remove_language(
    access: ProjectAccess,
    Last(code): Last,
) -> Result<Json<Languages>, Error> {
    access.may_change(Permission::TypesManage).await?;
    let mut db = access.db_to_change().await?;
    let main = types::is_main(&mut db, &code).await?;
    if main.ok_or(Error::NotFound)? {
        return Err(Error::Conflict(
            "main_language",
            "The main language cannot be removed.",
        ));
    }
    if !types::remove_language(&mut db, &code).await? {
        return Err(Error::Conflict(
            "has_entries",
            "Entries are written in this language. Deleted ones count until they are erased after 30 days.",
        ));
    }
    let project = db.project.0;
    access
        .record(&mut db, Action::LanguageRemoved, ("project", project))
        .await?;
    db.commit().await?;
    all_languages(&access).await
}

/// Entries, newest change first, 50 for each page.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/entries", tag = "Entries", params(("project" = String, Path), EntriesQuery), responses(
    (status = 200, body = Entries),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(
    access: ProjectAccess,
    Query(query): Query<EntriesQuery>,
) -> Result<Json<Entries>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let rows = entries::list(&mut db, &query).await?;
    let (entries, more) = if query.ids.is_some() {
        (rows, false)
    } else {
        entries::cut(rows)
    };
    Ok(Json(Entries { entries, more }))
}

pub(super) async fn whole(db: &mut ProjectDb, id: EntryId, who: UserId) -> Result<Entry, Error> {
    let entry = entries::read(db, id).await?.ok_or(Error::NotFound)?;
    Ok(Entry {
        entry,
        versions: entries::languages(db, id, who).await?,
        live: publishing::live(db, id).await?,
        reviews: reviews::of(db, id).await?,
        planned: plans::list(db, Some(id), 50).await?,
    })
}

/// One entry, without its values.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/entries/{entry_id}", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path)), responses(
    (status = 200, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read(access: ProjectAccess, Id(id): Id<EntryId>) -> Result<Json<Entry>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    Ok(Json(whole(&mut db, id, access.user()).await?))
}

pub(super) struct Draft<'a> {
    pub entry: EntryId,
    pub language: &'a str,
    pub main: bool,
    /// The version that the person changed.
    pub number: i32,
    pub document: &'a Map<String, serde_json::Value>,
}

/// The entries and files of a document that do not exist, or that a field does not take.
async fn missing(db: &mut ProjectDb, checked: &Checked) -> Result<Vec<Problem>, Error> {
    let entries = entries::types_of(db, &checked.targets()).await?;
    let unknown = checked.references.iter().filter(|found| {
        let of = entries.get(&found.target);
        !of.is_some_and(|of| found.types.contains(of))
    });
    let unknown = unknown.map(|found| Problem::new(found.path.as_str(), "unknown_entry"));
    let gone = publishing::unknown_files(db, &checked.media).await?;
    Ok(unknown.chain(gone).collect())
}

/// Checks the document and adds it as the newest version. Webhooks hear about it as `event`.
pub(super) async fn save(
    db: &mut ProjectDb,
    user: UserId,
    of: &ContentType,
    schema: &Schema,
    draft: Draft<'_>,
    event: Event,
) -> Result<(), Error> {
    let checked = document::check(schema, of, draft.document, draft.main, Purpose::Save)
        .map_err(Error::InvalidContent)?;
    let missing = missing(db, &checked).await?;
    if !missing.is_empty() {
        return Err(Error::InvalidContent(missing));
    }

    let newest = entries::document(db, draft.entry, draft.language, None).await?;
    let (number, before) = newest.unzip();
    let number = number.unwrap_or(0);
    let mut document = Stored::write(schema, of, &checked.document);
    if let Some(before) = &before {
        document.keep(schema, of, before);
    }
    // Saving the same again is no new version, also when it was sent twice by accident.
    // One that was stored before texts had blocks says the same in other words.
    let same = |before: Stored| {
        before == document || {
            let before = before.read(schema, of);
            document::check(schema, of, &before, draft.main, Purpose::Save)
                .is_ok_and(|before| before.document == checked.document)
        }
    };
    if before.is_some_and(same) {
        return Ok(());
    }
    if number != draft.number {
        return Err(changed_meanwhile());
    }
    let slug = checked.slug.as_ref();
    let new = NewVersion {
        entry: draft.entry,
        of: of.id,
        language: draft.language,
        number: number + 1,
        document: &document,
        title: checked.title.as_deref(),
        slug: slug.map(|(_, slug)| slug.as_str()),
        references: &checked.references,
        media: &checked.files(),
        values: &values::rows(of, document.by_slot(), draft.main, values::Of::Drafts),
        user,
    };
    let problems = match entries::save(db, new).await? {
        Saved::Done => {
            let data = Data {
                entry: Some(draft.entry),
                of: &of.key,
                language: Some(draft.language),
                number: Some(number + 1),
                ..Data::default()
            };
            return webhooks::store::tell(db, event, data).await;
        }
        Saved::AddressTaken => {
            let path = checked.slug.map(|(path, _)| path).unwrap_or_default();
            vec![Problem::new(path, "taken")]
        }
        Saved::Chosen(paths) => paths
            .into_iter()
            .map(|path| Problem::new(path, "chosen_already"))
            .collect(),
        Saved::Same(fields) => values::problems(of, &fields, "taken"),
    };
    Err(Error::InvalidContent(problems))
}

/// Whoever fills in a form for an older version sees other fields than the ones that count now.
fn same_type(of: &ContentType, version: Option<i32>) -> Result<(), Error> {
    if version.is_none_or(|version| version == of.version) {
        return Ok(());
    }
    Err(Error::Conflict(
        "type_changed",
        "The content type has a newer version. Read it before you save.",
    ))
}

/// Create an entry in the main language.
///
/// Needs `content.create`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries", tag = "Entries", params(("project" = String, Path)), request_body = CreateEntry, responses(
    (status = 201, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`already_exists`: this type has only one entry. `type_archived`, `type_changed` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_content` with a list of `problems`, or `invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn create(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<CreateEntry>,
) -> Result<(StatusCode, Json<Entry>), Error> {
    access.may_change(Permission::ContentCreate).await?;
    app.limit("entry", &access.user().0.to_string(), 600, HOUR)
        .await?;
    let mut db = access.db_to_change().await?;
    let schema = types::schema(&mut db).await?;
    let of = schema
        .get(&input.r#type)
        .filter(|of| of.kind != TypeKind::Component)
        .ok_or_else(|| Error::InvalidFields(vec![("type", "unknown")]))?;
    if of.archived_at.is_some() {
        return Err(Error::Conflict(
            "type_archived",
            "This type is archived, so it takes no new entries.",
        ));
    }
    same_type(of, input.type_version)?;
    let single = of.kind == TypeKind::Single;
    let id = entries::create(&mut db, of.id, single, access.user())
        .await?
        .ok_or(Error::Conflict(
            "already_exists",
            "This type has one entry, and it is there already, perhaps among the deleted ones.",
        ))?;
    let languages = types::languages(&mut db).await?;
    let main = languages.iter().find(|language| language.main);
    let draft = Draft {
        entry: id,
        language: &main.ok_or(Error::Internal)?.code,
        main: true,
        number: 0,
        document: &document::with_defaults(&schema, of, &input.document),
    };
    let user = access.user();
    save(&mut db, user, of, &schema, draft, Event::EntryCreated).await?;
    access
        .record(&mut db, Action::EntryCreated, ("entry", id.0))
        .await?;
    let entry = whole(&mut db, id, access.user()).await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, Json(entry)))
}

/// The values of an entry in one language.
///
/// Needs `content.read`. An app gets no values of private fields.
#[utoipa::path(get, path = "/api/v1/projects/{project}/entries/{entry_id}/document", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path), DocumentQuery), responses(
    (status = 200, body = Document),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read_document(
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Query(query): Query<DocumentQuery>,
) -> Result<Json<Document>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let entry = entries::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let main = types::is_main(&mut db, &query.language).await?;
    let main = main.ok_or(Error::NotFound)?;
    let found = entries::document(&mut db, id, &query.language, query.number).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.get(&entry.r#type).ok_or(Error::Internal)?;
    let mut earlier_texts = false;
    let mut kept = Vec::new();
    let (number, document) = match found {
        Some((number, mut document)) => {
            if access.is_app() {
                document.take_private(&schema, of);
            }
            kept = document.kept(&schema, of);
            let mut document = document.read(&schema, of);
            earlier_texts = document::has_earlier_text(&schema, of, &document);
            if !main {
                let shared = |key: &str| {
                    let shared = |field: &Field| field.key == key && !field.localized;
                    of.fields.iter().any(shared)
                };
                document.retain(|key, _| !shared(key));
                kept.retain(|one| !shared(one.path.split('/').next().unwrap_or_default()));
            }
            document::in_form(&schema, of, &mut document, query.blocks);
            (number, document)
        }
        None if query.number.is_none() => (0, Map::new()),
        None => return Err(Error::NotFound),
    };
    Ok(Json(Document {
        language: query.language,
        number,
        type_version: of.version,
        earlier_texts,
        document,
        kept,
    }))
}

/// Check values against their type. Nothing is saved.
///
/// Needs `content.create` or `content.update`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/check", tag = "Entries", params(("project" = String, Path)), request_body = CheckEntry, responses(
    (status = 200, body = Problems, description = "The problems, at most 50. None means that it fits."),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check_entry(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<CheckEntry>,
) -> Result<Json<Problems>, Error> {
    if !access.has(Permission::ContentCreate) {
        access.may(Permission::ContentUpdate).await?;
    }
    app.limit("check-entry", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    let schema = types::schema(&mut db).await?;
    let of = schema
        .get(&input.r#type)
        .filter(|of| of.kind != TypeKind::Component)
        .ok_or_else(|| Error::InvalidFields(vec![("type", "unknown")]))?;
    let main = types::is_main(&mut db, &input.language).await?;
    let main = main.ok_or_else(|| Error::InvalidFields(vec![("language", "unknown")]))?;
    let purpose = if input.publish {
        Purpose::Publish
    } else {
        Purpose::Save
    };
    let problems = match document::check(&schema, of, &input.document, main, purpose) {
        Ok(checked) => missing(&mut db, &checked).await?,
        Err(problems) => problems,
    };
    Ok(Json(Problems { problems }))
}

/// Save the values of one language as a new version.
///
/// Needs `content.update`. A private field that an app leaves out keeps its value.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/document", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = SaveDocument, responses(
    (status = 200, body = Document),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `type_changed`, `entry_deleted` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_content` with a list of `problems`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn save_document(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<SaveDocument>,
) -> Result<Json<Document>, Error> {
    access.may_change(Permission::ContentUpdate).await?;
    app.limit("save", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    let head = entries::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if head.deleted {
        return Err(publishing::deleted());
    }
    let main = types::is_main(&mut db, &input.language).await?;
    let main = main.ok_or_else(|| Error::InvalidFields(vec![("language", "unknown")]))?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(head.type_id).ok_or(Error::Internal)?;
    same_type(of, input.type_version)?;
    let document = if access.is_app() {
        let newest = entries::document(&mut db, id, &input.language, None).await?;
        newest.map(|(_, newest)| newest.with_private(&schema, of, &input.document))
    } else {
        None
    };
    let draft = Draft {
        entry: id,
        language: &input.language,
        main,
        number: input.number,
        document: document.as_ref().unwrap_or(&input.document),
    };
    let user = access.user();
    save(&mut db, user, of, &schema, draft, Event::EntrySaved).await?;
    let saved = entries::document(&mut db, id, &input.language, None).await?;
    let (number, mut document) = saved.ok_or(Error::Internal)?;
    if access.is_app() {
        document.take_private(&schema, of);
    }
    let kept = document.kept(&schema, of);
    let mut document = document.read(&schema, of);
    document::in_form(&schema, of, &mut document, input.blocks);
    db.commit().await?;
    Ok(Json(Document {
        language: input.language,
        number,
        type_version: of.version,
        earlier_texts: false,
        document,
        kept,
    }))
}

/// Earlier versions, newest first, 50 for each page.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/entries/{entry_id}/versions", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path), VersionsQuery), responses(
    (status = 200, body = Versions),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn versions(
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Query(query): Query<VersionsQuery>,
) -> Result<Json<Versions>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    entries::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let rows = entries::versions(&mut db, id, &query.language, query.before).await?;
    let (versions, more) = entries::cut(rows);
    Ok(Json(Versions { versions, more }))
}

/// Entries that point to this one.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/entries/{entry_id}/uses", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path)), responses(
    (status = 200, body = Entries),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn uses(access: ProjectAccess, Id(id): Id<EntryId>) -> Result<Json<Entries>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    entries::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let (entries, more) = entries::cut(entries::uses(&mut db, id).await?);
    Ok(Json(Entries { entries, more }))
}

/// Delete an entry that no website shows and no other entry points to. It can be restored for 30 days.
///
/// Needs `content.delete`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/entries/{entry_id}", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path)), responses(
    (status = 200, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`still_live`, `in_use`, `entry_deleted` or `project_archived`")
))]
pub async fn delete(access: ProjectAccess, Id(id): Id<EntryId>) -> Result<Json<Entry>, Error> {
    access.may_change(Permission::ContentDelete).await?;
    let mut db = access.db_to_change().await?;
    let head = entries::hold_to_delete(&mut db, id)
        .await?
        .ok_or(Error::NotFound)?;
    if head.deleted {
        return Err(publishing::deleted());
    }
    if !publishing::live(&mut db, id).await?.is_empty() {
        return Err(Error::Conflict(
            "still_live",
            "Websites still show it. Take it offline first.",
        ));
    }
    if !entries::uses(&mut db, id).await?.is_empty() {
        return Err(Error::Conflict(
            "in_use",
            "Other entries point to it. Change them first.",
        ));
    }
    plans::cancel_all(&mut db, id).await?;
    let erase_at = entries::delete(&mut db, id, access.user()).await?;
    let project = db.project;
    let task = Task::EraseEntry { project, entry: id };
    outbox::add_task(&mut db, task, Some(erase_at)).await?;
    access
        .record(&mut db, Action::EntryDeleted, ("entry", id.0))
        .await?;
    let entry = whole(&mut db, id, access.user()).await?;
    tell_about(&mut db, Event::EntryDeleted, &entry).await?;
    db.commit().await?;
    Ok(Json(entry))
}

async fn tell_about(db: &mut ProjectDb, event: Event, entry: &Entry) -> Result<(), Error> {
    let data = Data {
        entry: Some(entry.entry.id),
        of: &entry.entry.r#type,
        ..Data::default()
    };
    webhooks::store::tell(db, event, data).await
}

/// Bring a deleted entry back.
///
/// Needs `content.delete`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/restore", tag = "Entries", params(("project" = String, Path), ("entry_id" = EntryId, Path)), responses(
    (status = 200, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn restore(access: ProjectAccess, Id(id): Id<EntryId>) -> Result<Json<Entry>, Error> {
    access.may_change(Permission::ContentDelete).await?;
    let mut db = access.db_to_change().await?;
    let head = entries::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if head.deleted {
        let schema = types::schema(&mut db).await?;
        let of = schema.by_id(head.type_id).ok_or(Error::Internal)?;
        entries::restore(&mut db, id, of).await?;
        access
            .record(&mut db, Action::EntryRestored, ("entry", id.0))
            .await?;
    }
    let entry = whole(&mut db, id, access.user()).await?;
    if head.deleted {
        tell_about(&mut db, Event::EntryRestored, &entry).await?;
    }
    db.commit().await?;
    Ok(Json(entry))
}

#[cfg(test)]
mod tests {
    use super::language_code;

    #[test]
    fn language_codes_get_one_form() {
        for (given, code) in [
            ("en", "en"),
            (" DE-ch ", "de-CH"),
            ("zh-hant-tw", "zh-Hant-TW"),
            ("es-419", "es-419"),
        ] {
            assert_eq!(language_code(given).unwrap(), code);
        }
        for wrong in ["", "e", "english", "en_US", "en-", "en-US-GB", "12"] {
            assert!(language_code(wrong).is_err(), "{wrong}");
        }
    }
}
