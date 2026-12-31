//! Uploading a file, reading it, and what is told about it.

use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use time::{Duration, OffsetDateTime};

use super::{
    dto::{
        AskForPart, ChangeMedia, ChangeVisibility, Media, MediaList, MediaQuery, MediaState,
        MediaUses, PartAddress, Parts, StartUpload, Upload, Visibility,
    },
    folders, moves, organize,
    store::{self, New, PER_PAGE, Row, Words},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::HOUR,
    modules::{
        audit::Action,
        content::{self, document::writable},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::MediaId,
            permission::Permission,
            service::words,
            settings,
        },
        usage::{self, full::Full},
    },
    storage::{IN_PARTS_FROM, PART, Storage},
    workers::outbox::{self, Task},
};

const MOST_TAGS: usize = 20;

pub(super) fn name(text: &str) -> Result<String, &'static str> {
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

pub(super) fn note(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.chars().count() > 2000 {
        return Err("too_long");
    }
    writable(text, true)
        .then(|| text.to_owned())
        .ok_or("invalid_characters")
}

/// In small letters, sorted, and each one once.
pub(super) fn tags(given: &[String]) -> Result<Vec<String>, &'static str> {
    if given.len() > MOST_TAGS {
        return Err("too_many");
    }
    let mut tags = Vec::new();
    for tag in given {
        let tag = tag.split_whitespace().collect::<Vec<_>>().join(" ");
        let tag = tag.to_lowercase();
        if tag.is_empty() || tag.chars().count() > 40 {
            return Err("invalid_tag");
        }
        // Commas stand between tags when somebody types several.
        if tag.contains(',') || !writable(&tag, false) {
            return Err("invalid_tag");
        }
        tags.push(tag);
    }
    tags.sort_unstable();
    tags.dedup();
    Ok(tags)
}

pub(super) fn no_storage() -> Error {
    Error::Conflict("no_storage", "This server has no storage for files yet.")
}

/// Uploading is one right and replacing another. Both send a file.
async fn may_send(access: &ProjectAccess) -> Result<(), Error> {
    if access.has(Permission::MediaReplace) {
        return access.not_archived();
    }
    access.may_change(Permission::MediaUpload).await
}

/// How many parts, and what the last one holds.
fn parts_of(bytes: u64) -> (u64, u64) {
    let count = bytes.div_ceil(PART).max(1);
    (count, bytes - (count - 1) * PART)
}

/// Files that can be used, 60 for each page. Or the trash.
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
    let kinds = ["image", "video", "audio", "file"];
    let known = query.kinds.as_deref().unwrap_or("image").split(',');
    if !known.into_iter().all(|kind| kinds.contains(&kind)) {
        return Err(Error::BadRequest);
    }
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
        scans: app.settings.scanner.is_some(),
    }))
}

/// Start an upload. The answer holds the address for the file itself. The new file is private.
///
/// Needs `media.upload`, or `media.replace` for new content of a file.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media", tag = "Media", params(("project" = String, Path)), request_body = StartUpload, responses(
    (status = 201, body = Upload),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`limit_reached`, `no_storage` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `bytes` can be `required` or `too_big`, and `folder` and `replaces` can be `unknown`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn start(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<StartUpload>,
) -> Result<(StatusCode, Json<Upload>), Error> {
    access
        .may_change(match input.replaces {
            Some(_) => Permission::MediaReplace,
            None => Permission::MediaUpload,
        })
        .await?;
    let storage = app.storage.as_deref().ok_or_else(no_storage)?;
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
        folder: &moves::new_folder()?,
        bytes,
        user: access.user(),
        // New content has the place of the file it is for.
        folder_id: input.folder.filter(|_| input.replaces.is_none()),
        replaces: input.replaces,
    };
    let mut db = access.db_to_count().await?;
    if let Some(folder) = new.folder_id
        && !folders::exists(&mut db, folder).await?
    {
        return Err(Error::InvalidFields(vec![("folder", "unknown")]));
    }
    if let Some(replaces) = input.replaces {
        let old = store::read(&mut db, replaces).await?;
        if !old.is_some_and(|old| old.is_usable()) {
            return Err(Error::InvalidFields(vec![("replaces", "unknown")]));
        }
    }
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
    let upload = if input.bytes > IN_PARTS_FROM {
        match start_parts(&access, storage, id, &key, input.bytes).await {
            Ok(upload) => upload,
            Err(error) => {
                // Without a way to send it, it must not take up space for a day.
                let mut db = access.db_to_change().await?;
                store::delete(&mut db, id).await?;
                db.commit().await?;
                return Err(error);
            }
        }
    } else {
        Upload {
            id,
            url: Some(storage.upload_address(&key, input.bytes, now)),
            parts: None,
        }
    };
    Ok((StatusCode::CREATED, Json(upload)))
}

async fn start_parts(
    access: &ProjectAccess,
    storage: &Storage,
    id: MediaId,
    key: &str,
    bytes: u64,
) -> Result<Upload, Error> {
    let upload = storage.start_parts(key).await?;
    let mut db = access.db_to_change().await?;
    store::in_parts(&mut db, id, &upload).await?;
    db.commit().await?;
    let (count, _) = parts_of(bytes);
    Ok(Upload {
        id,
        url: None,
        parts: Some(Parts { count, bytes: PART }),
    })
}

/// Get the address for one part of a large file. Ask again when its 15 minutes are over.
///
/// Needs `media.upload` or `media.replace`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/parts", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), request_body = AskForPart, responses(
    (status = 200, body = PartAddress),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`not_in_parts`: the file goes in one piece, or it was sent already. `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn part(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
    Json(input): Json<AskForPart>,
) -> Result<Json<PartAddress>, Error> {
    may_send(&access).await?;
    let storage = app.storage.as_deref().ok_or_else(no_storage)?;
    let mut db = access.db_to_change().await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    drop(db);
    let upload = row
        .upload_id
        .as_deref()
        .filter(|_| row.state == MediaState::Waiting)
        .ok_or(Error::Conflict(
            "not_in_parts",
            "This file does not go in parts, or it was sent already.",
        ))?;
    let (count, last) = parts_of(u64::try_from(row.bytes).map_err(|_| Error::Internal)?);
    let bytes = match input.number {
        number if number == count => last,
        number if (1..count).contains(&number) => PART,
        _ => return Err(Error::InvalidFields(vec![("number", "unknown")])),
    };
    let now = OffsetDateTime::now_utc();
    let url = storage.part_address(&row.upload(), (upload, input.number), bytes, now);
    Ok(Json(PartAddress { url }))
}

/// Say that the file was sent. The worker checks it, and `state` tells the result.
///
/// Needs `media.upload` or `media.replace`.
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
    may_send(&access).await?;
    let mut db = access.db_to_change().await?;
    let mut row = store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if row.state == MediaState::Waiting {
        store::check(&mut db, id).await?;
        row.state = MediaState::Checking;
        let project = db.project;
        outbox::add_task(&mut db, Task::CheckMedia { project, media: id }, None).await?;
        if row.replaces.is_none() {
            access
                .record(&mut db, Action::MediaUploaded, ("media", id.0))
                .await?;
        }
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

/// Save a file on a computer, under its name. Sends the browser on to an address that ends after 30 minutes.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/{media_id}/file", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 303, description = "`Location` holds the address"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`no_storage`")
))]
pub async fn file(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Response, Error> {
    access.may(Permission::ContentRead).await?;
    let storage = app.storage.as_deref().ok_or_else(no_storage)?;
    let mut db = access.db().await?;
    let row = store::read(&mut db, id).await?;
    let row = row.filter(Row::is_usable).ok_or(Error::NotFound)?;
    let stored = &row.stored;
    let extension = stored.extension.as_deref().ok_or(Error::Internal)?;
    let key = stored.file(None, extension);
    let address = storage.read_address(stored.bucket(), &key, Some(&row.save_as()));
    let address = HeaderValue::from_str(&address).map_err(|_| Error::Internal)?;
    let headers = [
        (header::LOCATION, address),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
    ];
    Ok((StatusCode::SEE_OTHER, headers).into_response())
}

/// Entries that show this file, and whether websites get it.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/{media_id}/uses", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = MediaUses),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn uses(access: ProjectAccess, Id(id): Id<MediaId>) -> Result<Json<MediaUses>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let rows = content::entries::uses_of_media(&mut db, id).await?;
    let (entries, more) = content::entries::cut(rows);
    Ok(Json(MediaUses {
        entries,
        more,
        live_in: store::live_in(&mut db, id).await?,
        is_share_picture: settings::website(&mut db).await?.share_picture == Some(id),
    }))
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

/// Change the name and what is told about the file. Its address stays.
///
/// Needs `media.edit`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/media/{media_id}", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), request_body = ChangeMedia, responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `tags` can be `too_many` or `invalid_tag`")
))]
pub async fn change(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
    Json(input): Json<ChangeMedia>,
) -> Result<Json<Media>, Error> {
    access.may_change(Permission::MediaEdit).await?;
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?;
    let row = row.filter(Row::is_usable).ok_or(Error::NotFound)?;
    if input.revision.is_some_and(|read| read != row.revision) {
        return Err(Error::Conflict(
            "changed_meanwhile",
            "Someone else changed this file while the page was open.",
        ));
    }
    let mut form = Form::default();
    let name = form.read("name", name(&input.name));
    let texts = descriptions(&mut db, &input.descriptions).await?;
    let texts = form.read("descriptions", texts);
    let captions = match &input.captions {
        Some(given) => descriptions(&mut db, given).await?.map(Some),
        None => Ok(None),
    };
    let captions = form.read("captions", captions);
    let note = form.read("note", input.note.as_deref().map(note).transpose());
    let tags = form.read("tags", input.tags.as_deref().map(tags).transpose());
    let (Some(name), Some(texts), Some(captions), Some(note), Some(tags)) =
        (name, texts, captions, note, tags)
    else {
        return Err(form.refuse());
    };
    let words = Words {
        name: &name,
        descriptions: &texts,
        captions: captions.as_ref(),
        note: note.as_deref(),
        tags: tags.as_deref(),
    };
    store::change(&mut db, id, words).await?;
    access
        .record(&mut db, Action::MediaChanged, ("media", id.0))
        .await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

/// Make a file public, or private again. Its address changes with it, and an address that was closed never opens again.
/// Publishing an entry makes its files public without this.
///
/// Needs `media.open`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/visibility", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), request_body = ChangeVisibility, responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`is_live`: a website shows it. `is_share_picture`, `files_not_ready` or `project_archived`")
))]
pub async fn change_visibility(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
    Json(input): Json<ChangeVisibility>,
) -> Result<Json<Media>, Error> {
    access.may_change(Permission::MediaOpen).await?;
    let row = moves::with_copies(
        &app.database,
        app.storage.as_ref(),
        access.project.id,
        moves::FOR_A_PERSON,
        || change_visibility_once(&access, id, input.visibility),
    )
    .await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

async fn change_visibility_once(
    access: &ProjectAccess,
    id: MediaId,
    wanted: Visibility,
) -> Result<Row, Error> {
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?;
    let row = row.filter(Row::is_usable).ok_or(Error::NotFound)?;
    if row.stored.visibility == wanted {
        return Ok(row);
    }
    let action = match wanted {
        Visibility::Public => {
            moves::open(&mut db, &[id.0]).await?;
            Action::MediaOpened
        }
        Visibility::Private => {
            if !store::live_in(&mut db, id).await?.is_empty() {
                return Err(Error::Conflict(
                    "is_live",
                    "A website shows this file. Take the entries offline first.",
                ));
            }
            organize::not_share_picture(&mut db, id).await?;
            moves::close(&mut db, &row).await?;
            Action::MediaClosed
        }
    };
    access.record(&mut db, action, ("media", id.0)).await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(row)
}

/// Move a file that nothing shows to the trash, where it stays for 30 days. An upload that is not finished is stopped.
///
/// Needs `media.delete`. Stopping an upload needs only `media.upload` or `media.replace`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/media/{media_id}", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 204),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`in_use`, `is_share_picture` or `project_archived`")
))]
pub async fn delete(access: ProjectAccess, Id(id): Id<MediaId>) -> Result<StatusCode, Error> {
    if !access.has(Permission::MediaDelete) {
        may_send(&access).await?;
    }
    access.not_archived()?;
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    if row.state != MediaState::Ready && row.deleted_at.is_none() || row.replaces.is_some() {
        organize::stop_upload(&mut db, &row).await?;
    } else if !access.has(Permission::MediaDelete) {
        drop(db);
        access.may(Permission::MediaDelete).await?;
        return Err(Error::PermissionDenied);
    } else {
        organize::into_trash(&access, &mut db, &row).await?;
    }
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_are_small_sorted_and_only_there_once() {
        let given = |tags: &[&str]| tags.iter().map(|tag| (*tag).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            tags(&given(&[" Harbour  view", "night", "NIGHT"])),
            Ok(given(&["harbour view", "night"]))
        );
        for wrong in ["", " ", "a,b", "a\u{7}b"] {
            assert_eq!(tags(&given(&[wrong])), Err("invalid_tag"), "{wrong}");
        }
        assert_eq!(tags(&vec!["a".to_owned(); 21]), Err("too_many"));
    }

    #[test]
    fn the_last_part_holds_the_rest() {
        assert_eq!(parts_of(PART * 5), (5, PART));
        assert_eq!(parts_of(PART * 5 + 1), (6, 1));
        assert_eq!(parts_of(PART * 5 - 1), (5, PART - 1));
    }
}
