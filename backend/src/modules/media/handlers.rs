use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use rand::{TryRng, rngs::SysRng};
use time::{Duration, OffsetDateTime};

use super::{
    dto::{ChangeMedia, Media, MediaList, MediaQuery, MediaState, StartUpload, Upload},
    service,
    store::{self, New, PER_PAGE},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::HOUR,
    modules::{
        audit::Action,
        content::{self, document::writable, dto::Entries},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::MediaId,
            permission::Permission,
            service::words,
            settings,
        },
        usage::{self, full::Full},
    },
    workers::outbox::{self, Task},
};

fn name(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("required");
    }
    if text.chars().count() > 160 {
        return Err("too_long");
    }
    // These turn the direction of text around, so `exe.jpg` could be shown for a program.
    let turned = |letter: char| matches!(letter, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}');
    (writable(text, false) && !text.contains(turned))
        .then(|| text.to_owned())
        .ok_or("invalid_name")
}

fn folder() -> Result<String, Error> {
    let mut random = [0u8; 16];
    SysRng
        .try_fill_bytes(&mut random)
        .map_err(|_| Error::Internal)?;
    Ok(random.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Files that websites can use, the newest first, 60 for each page.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media", tag = "Media", params(("project" = String, Path), MediaQuery), responses(
    (status = 200, body = MediaList),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(
    State(app): State<App>,
    access: ProjectAccess,
    Query(query): Query<MediaQuery>,
) -> Result<Json<MediaList>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let mut rows = store::list(&mut db, &query).await?;
    let page = usize::try_from(PER_PAGE).unwrap_or(usize::MAX);
    let more = query.ids.is_none() && rows.len() > page;
    if more {
        rows.truncate(page);
    }
    let storage = app.storage.as_deref();
    Ok(Json(MediaList {
        media: rows.into_iter().map(|row| row.shown(storage)).collect(),
        more,
        most_bytes: storage.map(|storage| storage.settings.most_bytes),
    }))
}

/// Start an upload. The answer holds the address for the file itself.
///
/// Needs `media.upload`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media", tag = "Media", params(("project" = String, Path)), request_body = StartUpload, responses(
    (status = 201, body = Upload),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`limit_reached`, `no_storage` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `bytes` can be `required` or `too_big`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<StartUpload>,
) -> Result<(StatusCode, Json<Upload>), Error> {
    access.may_change(Permission::MediaUpload).await?;
    let storage = app.storage.as_deref().ok_or(Error::Conflict(
        "no_storage",
        "This server has no storage for files yet.",
    ))?;
    let mut form = Form::default();
    let name = form.read("name", name(&input.name));
    let bytes = match input.bytes {
        0 => Err("required"),
        bytes if bytes > storage.settings.most_bytes => Err("too_big"),
        bytes => i64::try_from(bytes).map_err(|_| "too_big"),
    };
    let bytes = form.read("bytes", bytes);
    let (Some(name), Some(bytes)) = (name, bytes) else {
        return Err(form.refuse());
    };
    app.limit("upload", &access.user().0.to_string(), 500, HOUR)
        .await?;

    let id = MediaId::new();
    let start = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(start, _)| start);
    let file_name = match words(start, 60) {
        words if words.is_empty() => "file".to_owned(),
        words => words,
    };
    let new = New {
        id,
        name: &name,
        file_name: &file_name,
        folder: &folder()?,
        bytes,
        user: access.user(),
    };
    let mut db = access.db_to_count().await?;
    let limits = usage::store::limits(&mut db, &app.settings.limits).await?;
    if let Some(most) = limits.bytes {
        let used = store::bytes(&mut db).await?;
        if used.saturating_add(bytes) > most {
            return Err(Error::LimitReached(Full::Storage(used, most)));
        }
    }
    store::add(&mut db, new).await?;
    let now = OffsetDateTime::now_utc();
    let project = db.project;
    let task = Task::TidyUpload { project, media: id };
    outbox::add_task(&mut db, task, Some(now + Duration::DAY)).await?;
    db.commit().await?;
    let key = format!("{}/{}", project.0, id.0);
    let url = storage.upload_address(&key, input.bytes, now);
    Ok((StatusCode::CREATED, Json(Upload { id, url })))
}

/// Say that the file was sent. The worker checks it, and `state` tells the result.
///
/// Needs `media.upload`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/uploaded", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn uploaded(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Json<Media>, Error> {
    access.may_change(Permission::MediaUpload).await?;
    let mut db = access.db_to_change().await?;
    let mut row = store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if row.state == MediaState::Waiting {
        store::check(&mut db, id).await?;
        row.state = MediaState::Checking;
        let project = db.project;
        outbox::add_task(&mut db, Task::CheckMedia { project, media: id }, None).await?;
        access
            .record(&mut db, Action::MediaUploaded, ("media", id.0))
            .await?;
    }
    db.commit().await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/{media_id}", tag = "Media", summary = "One file", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Json<Media>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

/// Entries that show this file.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/{media_id}/uses", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = Entries),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn uses(access: ProjectAccess, Id(id): Id<MediaId>) -> Result<Json<Entries>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let rows = content::entries::uses_of_media(&mut db, id).await?;
    let (entries, more) = content::entries::cut(rows);
    Ok(Json(Entries { entries, more }))
}

async fn descriptions(
    db: &mut ProjectDb,
    given: &BTreeMap<String, String>,
) -> Result<Result<BTreeMap<String, String>, &'static str>, Error> {
    let known = content::types::languages(db).await?;
    let mut done = BTreeMap::new();
    for (language, text) in given {
        let text = text.trim();
        if !known.iter().any(|known| known.code == *language) {
            return Ok(Err("unknown_language"));
        }
        if text.chars().count() > 500 {
            return Ok(Err("too_long"));
        }
        if !writable(text, false) {
            return Ok(Err("invalid_characters"));
        }
        if !text.is_empty() {
            done.insert(language.clone(), text.to_owned());
        }
    }
    Ok(Ok(done))
}

/// Change the name and what the picture shows. The address of the file stays.
///
/// Needs `media.upload`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/media/{media_id}", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), request_body = ChangeMedia, responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
    Json(input): Json<ChangeMedia>,
) -> Result<Json<Media>, Error> {
    access.may_change(Permission::MediaUpload).await?;
    let mut db = access.db_to_change().await?;
    store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    let mut form = Form::default();
    let name = form.read("name", name(&input.name));
    let texts = descriptions(&mut db, &input.descriptions).await?;
    let texts = form.read("descriptions", texts);
    let (Some(name), Some(texts)) = (name, texts) else {
        return Err(form.refuse());
    };
    store::change(&mut db, id, &name, &texts).await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

/// Delete a file that nothing shows. This cannot be undone.
///
/// Needs `media.delete`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/media/{media_id}", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 204),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`in_use`, `is_share_picture` or `project_archived`")
))]
pub async fn delete(access: ProjectAccess, Id(id): Id<MediaId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::MediaDelete).await?;
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if !content::entries::uses_of_media(&mut db, id)
        .await?
        .is_empty()
    {
        return Err(Error::Conflict(
            "in_use",
            "Entries show this file. Take it out of them first.",
        ));
    }
    // The picture is held, and saving the settings holds it too, so nobody chooses it from here on.
    if settings::website(&mut db).await?.share_picture == Some(id) {
        return Err(Error::Conflict(
            "is_share_picture",
            "The website defaults use this picture. Choose another one there first.",
        ));
    }
    store::delete(&mut db, id).await?;
    service::erase(&mut db, &[row]).await?;
    access
        .record(&mut db, Action::MediaDeleted, ("media", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
