//! Preparing a new version of a type, looking at what it would do, and publishing it.

use std::collections::{BTreeSet, HashSet};

use axum::{
    Json,
    extract::{FromRequestParts, Query, RawPathParams, State},
    http::{StatusCode, request::Parts},
};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    changes::{self, Change, DraftField, FieldNote, TypeProblem},
    document::Problem,
    drafts::{self, InEnvironment, WebsiteUse},
    dto::{ContentType, TypeKind},
    effects::{self, Effects},
    handlers::{changed_meanwhile, may_see_types},
    jobs::{
        self,
        dto::TypeJob,
        store::{NewJob, Work},
    },
    releases::{check::fingerprint, compare::with_components},
    settings::Settings,
    shape::{Schema, Shape},
    stored::TypeCopy,
    types, values,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::limiter::{HOUR, MINUTE},
    modules::{
        audit::Action,
        projects::{
            access::{Id, ProjectAccess, ProjectDb, still_may_publish_types},
            ids::{FieldId, JobId, TypeId},
            permission::Permission,
        },
        websites::{dto::EnvironmentKind, handlers::open_environment},
    },
};

#[derive(Serialize, ToSchema)]
pub struct TypeDraft {
    pub type_id: TypeId,
    /// Goes up with every save. Send it back with the next one.
    pub revision: i32,
    /// The version it was made from.
    pub based_on: i32,
    /// In the order that editors will see. Retired ones are there too.
    pub fields: Vec<DraftField>,
    /// Compared with the newest version.
    pub changes: Vec<FieldNote>,
    /// The fields stand in another order.
    pub moved: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub changed_at: OffsetDateTime,
    pub changed_by: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveField {
    /// Missing for a new field. The server gives it one, and the answer has it.
    #[serde(default)]
    pub id: Option<FieldId>,
    #[schema(example = "headline")]
    pub key: String,
    #[schema(example = "Headline")]
    pub name: String,
    #[serde(default)]
    pub help: String,
    pub shape: Shape,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub localized: bool,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub retired: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveDraft {
    /// The draft that you changed. 0 when there was none.
    pub revision: i32,
    /// The version of the type that you see.
    pub based_on: i32,
    /// Every field of the type, also the retired ones, and new ones. A new one that is missing is gone.
    pub fields: Vec<SaveField>,
}

#[derive(Deserialize, IntoParams, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Revision {
    /// The draft that you looked at. 0 when there was none.
    pub revision: i32,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishType {
    pub revision: i32,
    /// From the check that you looked at.
    pub seen: String,
    /// Fields with a start value that entries without a value shall get. The work goes on in the background.
    #[serde(default)]
    pub fill: Vec<FieldId>,
}

/// What a draft would do.
#[derive(Serialize, ToSchema)]
pub struct TypeReview {
    pub revision: i32,
    pub based_on: i32,
    /// The number that the version would get.
    pub number: i32,
    pub changes: Vec<FieldNote>,
    pub moved: bool,
    /// With any of them it cannot be published.
    pub problems: Vec<TypeProblem>,
    /// Counted now, in development. Empty when there are problems.
    pub effects: Effects,
    /// Which version websites of each environment get today. Only development changes at once.
    pub environments: Vec<InEnvironment>,
    /// Fields that websites get today and would no longer get. Staging and production keep showing them until their next release.
    #[schema(example = json!(["supplier"]))]
    pub made_private: Vec<String>,
    /// Verified websites that read development.
    pub websites: i64,
    /// API keys of development that work.
    pub keys: i64,
    /// Apps that may read content.
    pub apps: i64,
    /// Send it back to publish exactly this.
    pub seen: String,
}

#[derive(Serialize, ToSchema)]
pub struct PublishedType {
    /// The number of the new version.
    pub number: i32,
    pub r#type: ContentType,
    /// Work that goes on in the background.
    pub jobs: Vec<TypeJob>,
}

#[derive(Serialize, ToSchema)]
pub struct TypeVersion {
    pub number: i32,
    /// Compared with the version before. Missing for the first one that is kept.
    pub changes: Option<Vec<FieldNote>>,
    pub moved: bool,
    /// How many fields it has, without retired ones.
    pub fields: usize,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    pub published_by: Option<String>,
    /// Environments whose websites get it.
    pub used_in: Vec<EnvironmentKind>,
}

#[derive(Serialize, ToSchema)]
pub struct TypeVersions {
    pub versions: Vec<TypeVersion>,
    pub more: bool,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct TypeVersionsQuery {
    /// Only versions older than this number.
    #[serde(default)]
    pub before: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct OneTypeVersion {
    pub number: i32,
    pub fields: Vec<DraftField>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    pub published_by: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct TypeUse {
    /// The key of the type that names this one.
    #[schema(example = "article")]
    pub key: String,
    pub name: String,
    pub field: String,
    pub field_name: String,
}

#[derive(Serialize, ToSchema)]
pub struct TypeUses {
    /// Fields of other types that hold it or link to it.
    pub types: Vec<TypeUse>,
    /// Its own entries, without deleted ones.
    pub entries: i64,
    pub environments: Vec<InEnvironment>,
    /// Verified websites, for those who may see them. A website may read every type of its environment.
    pub websites: Vec<WebsiteUse>,
    /// API keys that work, in every environment.
    pub keys: i64,
    /// Apps that may read content.
    pub apps: i64,
}

/// The type in the middle of the address, and the number at its end.
pub struct Numbered(TypeId, String);

impl Numbered {
    /// Read late, so that the project answers first.
    fn number(&self) -> Result<i32, Error> {
        self.1.parse().map_err(|_| Error::NotFound)
    }

    pub(super) fn job(&self) -> Result<(TypeId, JobId), Error> {
        let id: Uuid = self.1.parse().map_err(|_| Error::NotFound)?;
        Ok((self.0, JobId(id)))
    }
}

impl FromRequestParts<App> for Numbered {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let params = RawPathParams::from_request_parts(parts, app).await;
        let params = params.map_err(|_| Error::NotFound)?;
        let found = |wanted: &str| {
            let mut params = params.iter();
            params.find_map(|(name, text)| (name == wanted).then(|| text.to_owned()))
        };
        let of = found("type_id").ok_or(Error::Internal)?;
        let of: Uuid = of.parse().map_err(|_| Error::NotFound)?;
        Ok(Self(
            of.into(),
            (found("number").or_else(|| found("job_id"))).ok_or(Error::Internal)?,
        ))
    }
}

fn archived() -> Error {
    Error::Conflict("type_archived", "This type is archived. Reopen it first.")
}

/// For the older addresses, which publish each change at once.
pub(super) async fn may_change_fields(db: &mut ProjectDb, of: &ContentType) -> Result<(), Error> {
    if of.archived_at.is_some() {
        return Err(archived());
    }
    if drafts::exists(db, of.id).await? {
        return Err(Error::Conflict(
            "draft_open",
            "This type has a draft. Publish or discard it before you change fields directly.",
        ));
    }
    Ok(())
}

async fn answer(db: &mut ProjectDb, of: &ContentType) -> Result<TypeDraft, Error> {
    let draft = drafts::read(db, of.id).await?.ok_or(Error::NotFound)?;
    let fields = draft.definition.0.fields;
    let (changes, moved) = changes::between(&fields, &changes::fields_of(of));
    Ok(TypeDraft {
        type_id: draft.type_id,
        revision: draft.revision,
        based_on: draft.based_on,
        fields,
        changes,
        moved,
        changed_at: draft.changed_at,
        changed_by: draft.changed_by,
    })
}

/// The draft of a type.
///
/// Needs `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types/{type_id}/draft", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 200, body = TypeDraft),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Unknown, or it has no draft")
))]
pub async fn read_draft(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
) -> Result<Json<TypeDraft>, Error> {
    access.may(Permission::TypesManage).await?;
    let mut db = access.db().await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    Ok(Json(answer(&mut db, of).await?))
}

/// Gives new fields their IDs, and refuses those that belong to another type.
fn named(
    of: &ContentType,
    before: &[DraftField],
    given: Vec<SaveField>,
) -> Result<Vec<DraftField>, Error> {
    let refuse = |problem| Err(Error::InvalidFields(vec![("fields", problem)]));
    if given.len() > types::MOST_FIELDS {
        return Err(Error::Conflict(
            "too_many",
            "A type can have at most 60 fields, retired ones included.",
        ));
    }
    let own: BTreeSet<Uuid> = of.fields.iter().map(|field| field.id.0).collect();
    let mut seen = BTreeSet::new();
    let mut fields = Vec::with_capacity(given.len());
    for field in given {
        let id = field.id.unwrap_or_else(FieldId::new);
        let known = own.contains(&id.0) || before.iter().any(|field| field.id == id);
        if field.id.is_some() && !known {
            return refuse("unknown_field");
        }
        if !seen.insert(id.0) {
            return refuse("same_field");
        }
        // Nobody ever had it, so there is nothing to keep.
        if field.retired && !own.contains(&id.0) {
            continue;
        }
        fields.push(DraftField {
            id,
            key: field.key,
            name: field.name,
            help: field.help,
            shape: field.shape,
            required: field.required,
            localized: field.localized,
            settings: field.settings,
            retired: field.retired,
        });
    }
    if !own.is_subset(&seen) {
        return refuse("missing_field");
    }
    Ok(fields)
}

/// Save the draft of a type. Nothing changes for entries and websites. It may be unfinished.
///
/// Needs `types.manage`.
#[utoipa::path(put, path = "/api/v1/projects/{project}/types/{type_id}/draft", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), request_body = SaveDraft, responses(
    (status = 200, body = TypeDraft),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `too_many`, `type_archived` or `project_archived`"),
    (status = 413, body = ErrorBody, description = "`too_large`: a draft can have 256 KB"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `unknown_field`, `missing_field` or `same_field`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn save_draft(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Json(input): Json<SaveDraft>,
) -> Result<Json<TypeDraft>, Error> {
    access.may_change(Permission::TypesManage).await?;
    app.limit("save-draft", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    if of.archived_at.is_some() {
        return Err(archived());
    }
    let before = drafts::read(&mut db, id).await?;
    if input.based_on != of.version
        || input.revision != before.as_ref().map_or(0, |draft| draft.revision)
    {
        return Err(changed_meanwhile());
    }
    let before = before.map(|draft| draft.definition.0.fields);
    let fields = named(of, &before.unwrap_or_default(), input.fields)?;
    keep(&access, &mut db, of, input.revision, fields).await?;
    let draft = answer(&mut db, of).await?;
    db.commit().await?;
    Ok(Json(draft))
}

async fn keep(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    of: &ContentType,
    revision: i32,
    fields: Vec<DraftField>,
) -> Result<(), Error> {
    drafts::save(db, of, revision, fields, access.user())
        .await?
        .ok_or_else(changed_meanwhile)?;
    access
        .record(db, Action::TypeDraftSaved, ("type", of.id.0))
        .await
}

/// The fields of another type as the first draft of a new one, with IDs of their own.
pub(super) async fn copy(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    from: &ContentType,
    to: &ContentType,
) -> Result<(), Error> {
    let mut fields = changes::fields_of(from);
    fields.retain(|field| !field.retired);
    for field in &mut fields {
        field.id = FieldId::new();
    }
    keep(access, db, to, 0, fields).await
}

/// Discard the draft of a type. The type stays as it is.
///
/// Needs `types.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/types/{type_id}/draft", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), Revision), responses(
    (status = 204, description = "Discarded"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Unknown, or it has no draft"),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile` or `project_archived`")
))]
pub async fn discard_draft(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Query(query): Query<Revision>,
) -> Result<StatusCode, Error> {
    access.may_change(Permission::TypesManage).await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    if !drafts::exists(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    if !drafts::discard(&mut db, id, Some(query.revision)).await? {
        return Err(changed_meanwhile());
    }
    access
        .record(&mut db, Action::TypeDraftDiscarded, ("type", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Make an earlier version the draft. Fields that came later stay as retired ones.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/draft/from/{number}", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), ("number" = i32, Path)), request_body = Revision, responses(
    (status = 200, body = TypeDraft),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `type_archived` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn draft_from(
    State(app): State<App>,
    access: ProjectAccess,
    place: Numbered,
    Json(input): Json<Revision>,
) -> Result<Json<TypeDraft>, Error> {
    access.may_change(Permission::TypesManage).await?;
    app.limit("save-draft", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(place.0).ok_or(Error::NotFound)?;
    if of.archived_at.is_some() {
        return Err(archived());
    }
    let version = drafts::one_version(&mut db, of.id, place.number()?).await?;
    let mut fields = version.ok_or(Error::NotFound)?.fields;
    for mut later in changes::fields_of(of) {
        if fields.iter().any(|field| field.id == later.id) {
            continue;
        }
        later.retired = true;
        let (key, mut number) = (later.key.clone(), 1);
        while fields.iter().any(|field| field.key == later.key) {
            number += 1;
            later.key = format!("{key}_{number}");
        }
        fields.push(later);
    }
    keep(&access, &mut db, of, input.revision, fields).await?;
    let draft = answer(&mut db, of).await?;
    db.commit().await?;
    Ok(Json(draft))
}

/// Everything that a check and publishing look at in the same way.
struct Looked {
    revision: i32,
    based_on: i32,
    changes: Vec<FieldNote>,
    moved: bool,
    merged: Schema,
    problems: Vec<TypeProblem>,
    /// Changes as soon as the draft, the type, or a type that holds it or is in it does.
    seen: String,
}

async fn look(db: &mut ProjectDb, schema: &Schema, of: &ContentType) -> Result<Looked, Error> {
    let draft = drafts::read(db, of.id).await?.ok_or(Error::NotFound)?;
    let fields = draft.definition.0.fields;
    let made = changes::prepare(schema, of, &fields);
    let new = made.schema.by_id(of.id).ok_or(Error::Internal)?;
    let (changes, moved) = changes::between(&changes::fields_of(new), &changes::fields_of(of));
    let mut inside = BTreeSet::new();
    with_components(&made.schema, &of.key, &mut inside);
    let holders = changes::holders(&made.schema, &of.key);
    let near = holders.iter().map(|of| of.key.as_str());
    let near: BTreeSet<&str> = near.chain(inside).collect();
    let near = near.into_iter().filter_map(|key| schema.get(key));
    let near = near.map(|of| {
        TypeCopy::from(&ContentType {
            entries: 0,
            changed_at: None,
            ..of.clone()
        })
    });
    let near: Vec<TypeCopy> = near.collect();
    let mut problems = made.problems;
    for field in new
        .fields
        .iter()
        .filter(|field| field.active() && field.shape.once())
    {
        let before = of.fields.iter().find(|before| before.id == field.id);
        if before.is_some_and(|before| !before.shape.once())
            && drafts::chosen_twice(db, field.id).await?
        {
            let given = fields.iter().find(|given| given.id == field.id);
            problems.extend(given.map(|given| TypeProblem::new(given, "shape", "chosen_twice")));
        }
    }
    Ok(Looked {
        revision: draft.revision,
        based_on: draft.based_on,
        changes,
        moved,
        problems,
        seen: fingerprint(&(draft.revision, draft.based_on, &fields, near))?,
        merged: made.schema,
    })
}

/// What the draft would change, what is wrong with it, and what it would do to entries. Nothing is changed.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/draft/check", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 200, body = TypeReview),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Unknown, or it has no draft"),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn check_draft(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<TypeId>,
) -> Result<Json<TypeReview>, Error> {
    access.may_change(Permission::TypesManage).await?;
    app.limit("check-type", &access.user().0.to_string(), 60, HOUR)
        .await?;
    // Holds nothing, because it can take seconds.
    let mut db = access.db().await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    let looked = look(&mut db, &schema, of).await?;
    let effects = if looked.problems.is_empty() {
        effects::read(&mut db, &schema, &looked.merged, id, &looked.changes).await?
    } else {
        Effects::default()
    };
    let new = looked.merged.by_id(id).ok_or(Error::Internal)?;
    let private = changes::newly_private(new, of);
    let made_private = new
        .fields
        .iter()
        .filter(|field| private.contains(&field.slot));
    let websites = drafts::websites(&mut db).await?.into_iter();
    let websites = websites.filter(|one| one.environment == EnvironmentKind::Development);
    Ok(Json(TypeReview {
        revision: looked.revision,
        based_on: looked.based_on,
        number: of.version + 1,
        made_private: made_private.map(|field| field.key.clone()).collect(),
        changes: looked.changes,
        moved: looked.moved,
        problems: looked.problems,
        effects,
        environments: drafts::in_environments(&mut db, of).await?,
        websites: i64::try_from(websites.count()).unwrap_or(i64::MAX),
        keys: drafts::keys(&mut db, Some(EnvironmentKind::Development)).await?,
        apps: drafts::apps(&mut db).await?,
        seen: looked.seen,
    }))
}

/// Make the draft the next version of the type. Development has it at once, staging and production after their next release.
///
/// Needs `types.manage` and `types.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/publish", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), request_body = PublishType, responses(
    (status = 200, body = PublishedType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Unknown, or it has no draft"),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`: check it again. `no_changes`, `type_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_content` with a list of `problems`, or `invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn publish_type(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Json(input): Json<PublishType>,
) -> Result<Json<PublishedType>, Error> {
    access.may_publish_types().await?;
    app.limit("publish-type", &access.user().0.to_string(), 60, HOUR)
        .await?;
    if !input.fill.is_empty() {
        jobs::handlers::limit(&app, &access).await?;
    }
    // Waits for everybody who is saving an entry, and they wait for it.
    let mut db = access.db_to_count().await?;
    if !still_may_publish_types(&mut db, access.user()).await? {
        return Err(Error::PermissionDenied);
    }
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    if of.archived_at.is_some() {
        return Err(archived());
    }
    let looked = look(&mut db, &schema, of).await?;
    if looked.revision != input.revision
        || looked.based_on != of.version
        || looked.seen != input.seen
    {
        return Err(changed_meanwhile());
    }
    if !looked.problems.is_empty() {
        let problems = looked.problems.iter();
        let problems =
            problems.map(|it| Problem::new(format!("{}/{}", it.key, it.setting), it.problem));
        return Err(Error::InvalidContent(problems.collect()));
    }
    if looked.changes.is_empty() && !looked.moved {
        return Err(Error::Conflict(
            "no_changes",
            "The draft is the same as the newest version.",
        ));
    }
    let new = looked.merged.by_id(id).ok_or(Error::Internal)?;
    let can_fill = |wanted: &FieldId| {
        let mut fields = new.fields.iter().filter(|field| field.active());
        new.kind != TypeKind::Component
            && fields.any(|field| field.id == *wanted && field.settings.default.is_some())
    };
    let fill: HashSet<FieldId> = input.fill.into_iter().collect();
    if !fill.iter().all(can_fill) {
        return Err(Error::InvalidFields(vec![("fill", "no_start_value")]));
    }
    drafts::write_fields(&mut db, new).await?;
    drafts::hold_choices(&mut db, new).await?;
    let converted = looked.changes.iter();
    if converted
        .flat_map(|note| &note.changes)
        .any(|change| *change == Change::KindChanged)
    {
        // Somebody approved what the entry said before (ASVS 2.3.1).
        let holders = changes::holders(&looked.merged, &new.key);
        let holders: Vec<TypeId> = holders.iter().map(|of| of.id).collect();
        types::end_approvals(&mut db, &holders).await?;
    }
    let number = types::keep_version(&mut db, id, access.user()).await?;
    let number = number.ok_or(Error::Internal)?;
    let mut works = Vec::new();
    let private = changes::newly_private(new, of);
    let development = open_environment(&mut db, EnvironmentKind::Development).await?;
    if !private.is_empty() {
        let work = drafts::take_out(&mut db, development, new, &private).await?;
        works.extend(work);
    }
    works.extend(fill.into_iter().map(Work::Fill));
    let mut added = Vec::new();
    for work in works {
        let new = NewJob {
            of: id,
            version: number,
            work,
            by: access.user(),
        };
        added.push(jobs::store::add(&mut db, new).await?);
    }
    let place = (development, EnvironmentKind::Development);
    let version = (new, number);
    added.extend(values::settle(&mut db, place, Some(of), version, access.user()).await?);
    drafts::discard(&mut db, id, None).await?;
    access
        .record(&mut db, Action::TypePublished, ("type", id.0))
        .await?;
    let r#type = types::schema(&mut db).await?;
    let r#type = r#type.by_id(id).ok_or(Error::Internal)?.clone();
    let mut jobs = jobs::store::list(&mut db, id).await?;
    jobs.retain(|job| added.contains(&job.id));
    db.commit().await?;
    Ok(Json(PublishedType {
        number,
        r#type,
        jobs,
    }))
}

/// Published versions of a type, newest first, 50 for each page. The newest 200 are kept.
///
/// Needs `content.read` or `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types/{type_id}/versions", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), TypeVersionsQuery), responses(
    (status = 200, body = TypeVersions),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list_versions(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
    Query(query): Query<TypeVersionsQuery>,
) -> Result<Json<TypeVersions>, Error> {
    may_see_types(&access).await?;
    let mut db = access.db().await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    let used = drafts::in_environments(&mut db, of).await?;
    let found = drafts::versions(&mut db, id, query.before).await?;
    let versions = found.iter().take(drafts::VERSIONS_PER_PAGE).enumerate();
    let versions = versions.map(|(place, version)| {
        let before = found.get(place + 1);
        let compared = before.map(|before| changes::between(&version.fields, &before.fields));
        let (changes, moved) = compared.unzip();
        let used = used.iter().filter(|used| used.version == version.number);
        TypeVersion {
            number: version.number,
            changes,
            moved: moved.unwrap_or(false),
            fields: version.fields.iter().filter(|field| !field.retired).count(),
            published_at: version.published_at,
            published_by: version.published_by.clone(),
            used_in: used.map(|used| used.environment).collect(),
        }
    });
    Ok(Json(TypeVersions {
        versions: versions.collect(),
        more: found.len() > drafts::VERSIONS_PER_PAGE,
    }))
}

/// One published version of a type, with its fields.
///
/// Needs `content.read` or `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types/{type_id}/versions/{number}", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path), ("number" = i32, Path)), responses(
    (status = 200, body = OneTypeVersion),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read_version(
    access: ProjectAccess,
    place: Numbered,
) -> Result<Json<OneTypeVersion>, Error> {
    may_see_types(&access).await?;
    let mut db = access.db().await?;
    let version = drafts::one_version(&mut db, place.0, place.number()?).await?;
    let version = version.ok_or(Error::NotFound)?;
    Ok(Json(OneTypeVersion {
        number: version.number,
        fields: version.fields,
        published_at: version.published_at,
        published_by: version.published_by,
    }))
}

/// Who uses a type: other types, entries, websites and apps.
///
/// Needs `content.read` or `types.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/types/{type_id}/uses", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 200, body = TypeUses),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn uses(access: ProjectAccess, Id(id): Id<TypeId>) -> Result<Json<TypeUses>, Error> {
    may_see_types(&access).await?;
    let mut db = access.db().await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    let types = schema.0.values().filter(|other| other.id != id);
    let types = types.flat_map(|other| {
        let naming = |field: &&super::dto::Field| field.shape.names().contains(&of.key.as_str());
        let naming = other.fields.iter().filter(naming);
        naming.map(|field| TypeUse {
            key: other.key.clone(),
            name: other.name.clone(),
            field: field.key.clone(),
            field_name: field.name.clone(),
        })
    });
    Ok(Json(TypeUses {
        types: types.collect(),
        entries: of.entries,
        environments: drafts::in_environments(&mut db, of).await?,
        websites: if access.has(Permission::WebsitesRead) {
            drafts::websites(&mut db).await?
        } else {
            Vec::new()
        },
        keys: drafts::keys(&mut db, None).await?,
        apps: drafts::apps(&mut db).await?,
    }))
}

async fn set_archived(
    access: ProjectAccess,
    id: TypeId,
    archive: bool,
) -> Result<Json<ContentType>, Error> {
    access.may_change(Permission::TypesManage).await?;
    // Nobody creates an entry at the same moment.
    let mut db = access.db_to_count().await?;
    types::lock(&mut db).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.by_id(id).ok_or(Error::NotFound)?;
    if of.kind == TypeKind::Component {
        return Err(Error::Conflict(
            "not_for_components",
            "A component has no entries of its own, so there is nothing to archive.",
        ));
    }
    if !types::archive(&mut db, id, archive, access.user()).await? {
        return Err(if archive {
            archived()
        } else {
            Error::Conflict("not_archived", "This type is not archived.")
        });
    }
    if archive {
        drafts::discard(&mut db, id, None).await?;
    }
    let action = if archive {
        Action::TypeArchived
    } else {
        Action::TypeReopened
    };
    access.record(&mut db, action, ("type", id.0)).await?;
    super::handlers::done(db, id).await
}

/// Archive a type. It takes no new entries, and its draft is discarded. Websites keep what they have.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/archive", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`type_archived`, `not_for_components` or `project_archived`")
))]
pub async fn archive(
    access: ProjectAccess,
    Id(id): Id<TypeId>,
) -> Result<Json<ContentType>, Error> {
    set_archived(access, id, true).await
}

/// Reopen an archived type.
///
/// Needs `types.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/types/{type_id}/reopen", tag = "Content types", params(("project" = String, Path), ("type_id" = TypeId, Path)), responses(
    (status = 200, body = ContentType),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`not_archived`, `not_for_components` or `project_archived`")
))]
pub async fn reopen(access: ProjectAccess, Id(id): Id<TypeId>) -> Result<Json<ContentType>, Error> {
    set_archived(access, id, false).await
}
