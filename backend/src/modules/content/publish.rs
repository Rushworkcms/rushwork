//! Publishing, taking offline, and looking at a draft on the website.

use axum::{Json, extract::State};

use super::{
    dto::{Entry, Preview, Publish, Published, StartPreview, Unpublish},
    entries,
    handlers::whole,
    preview::{self, Token},
    publishing::{self, Publication, Wanted},
    types,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::limiter::MINUTE,
    modules::{
        audit::Action,
        projects::{
            access::{Id, ProjectAccess},
            ids::EntryId,
            permission::Permission,
        },
        websites::{self, handlers::open_environment},
    },
};

/// Give the newest version of one language to the websites of an environment.
///
/// Needs `content.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/publish", tag = "Publishing", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = Publish, responses(
    (status = 200, body = Published),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`review_needed`, `changed_meanwhile`, `main_language_first`, `entry_deleted`, `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_content` with a list of `problems`, such as `required`. Or `invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn publish(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<Publish>,
) -> Result<Json<Published>, Error> {
    access.may_change(Permission::ContentPublish).await?;
    app.limit("publish", &access.user().0.to_string(), 120, MINUTE)
        .await?;
    let mut db = access.db().await?;
    let head = entries::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if head.deleted {
        return Err(publishing::deleted());
    }
    let environment = open_environment(&mut db, input.environment).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.0.values().find(|of| of.id == head.type_id);
    let new = Publication {
        environment,
        kind: input.environment,
        entry: id,
        language: &input.language,
        wanted: Wanted::Newest(input.number),
        user: access.user(),
    };
    publishing::publish(&mut db, of.ok_or(Error::Internal)?, &schema, new).await?;
    access
        .record(&mut db, Action::EntryPublished, ("entry", id.0))
        .await?;
    let missing = publishing::missing(&mut db, environment, id, &input.language).await?;
    let entry = whole(&mut db, id, access.user()).await?;
    db.commit().await?;
    Ok(Json(Published { entry, missing }))
}

/// Take an entry off the websites of an environment. The draft stays.
///
/// Needs `content.publish`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/unpublish", tag = "Publishing", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = Unpublish, responses(
    (status = 200, body = Entry),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived` or `project_archived`")
))]
pub async fn unpublish(
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<Unpublish>,
) -> Result<Json<Entry>, Error> {
    access.may_change(Permission::ContentPublish).await?;
    let mut db = access.db().await?;
    let head = entries::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    let environment = open_environment(&mut db, input.environment).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.0.values().find(|of| of.id == head.type_id);
    let of = of.ok_or(Error::Internal)?;
    let place = (environment, input.environment);
    if publishing::unpublish(&mut db, of, place, id, &input.language).await? {
        access
            .record(&mut db, Action::EntryUnpublished, ("entry", id.0))
            .await?;
    }
    let entry = whole(&mut db, id, access.user()).await?;
    db.commit().await?;
    Ok(Json(entry))
}

/// Get the address of an entry on the website, and a token that shows its newest version there.
///
/// Needs `content.read`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/entries/{entry_id}/preview", tag = "Publishing", params(("project" = String, Path), ("entry_id" = EntryId, Path)), request_body = StartPreview, responses(
    (status = 200, body = Preview),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`no_preview`: the environment has no website for it, or the type no path. `no_address`: the path needs the address of the entry. `entry_deleted`, `environment_archived` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start_preview(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<EntryId>,
    Json(input): Json<StartPreview>,
) -> Result<Json<Preview>, Error> {
    // A key and a token read nothing in an archived project either.
    access.may_change(Permission::ContentRead).await?;
    app.limit("preview", &access.user().0.to_string(), 60, MINUTE)
        .await?;
    let mut db = access.db().await?;
    let head = entries::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if head.deleted {
        return Err(publishing::deleted());
    }
    let environment = open_environment(&mut db, input.environment).await?;
    let origin = websites::store::preview_origin(&mut db, environment, input.environment).await?;
    let schema = types::schema(&mut db).await?;
    let of = schema.0.into_values().find(|of| of.id == head.type_id);
    let path = of.and_then(|of| of.preview_path);
    let (Some(origin), Some(path)) = (origin, path) else {
        return Err(Error::Conflict(
            "no_preview",
            "The environment needs a website for previews, and the content type needs a path on it.",
        ));
    };
    let slug = entries::slug(&mut db, id, &input.language).await?;
    let url = preview::address(&origin, &path, id, &input.language, slug.as_deref())?;
    let url = url.ok_or(Error::Conflict(
        "no_address",
        "Fill in the address of the entry and save it first.",
    ))?;
    let token = Token::new(db.project, environment, id);
    Ok(Json(Preview {
        url,
        origin,
        token: token.text(&app.settings.signing_key),
        ends_at: token.ends_at,
    }))
}
