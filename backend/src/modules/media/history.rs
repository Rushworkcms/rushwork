//! New content for a file, what it held before, and who did what.

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use uuid::Uuid;

use super::{
    dto::{FileVersions, Media, MediaActivity, MediaState, ReplaceMedia, Visibility},
    moves, service,
    store::{self, Row},
    versions,
};
use crate::{
    App,
    error::{Error, ErrorBody},
    modules::{
        audit::{self, Action},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{FileVersionId, MediaId},
            permission::Permission,
            settings,
        },
        websites::dto::EnvironmentKind,
    },
    workers::outbox::{self, Task},
};

const EVENTS: i64 = 50;

/// The address ends with the ID of the version. One that is no ID belongs to nothing.
fn ids((_, media, version): (String, String, String)) -> Result<(MediaId, FileVersionId), Error> {
    let id = |text: String| text.parse::<Uuid>().map_err(|_| Error::NotFound);
    Ok((id(media)?.into(), id(version)?.into()))
}

/// Where a file is seen from outside.
#[derive(PartialEq, Eq)]
struct Seen {
    live_in: Vec<EnvironmentKind>,
    is_share_picture: bool,
}

impl Seen {
    async fn of(db: &mut ProjectDb, id: MediaId) -> Result<Self, Error> {
        Ok(Self {
            live_in: store::live_in(db, id).await?,
            is_share_picture: settings::website(db).await?.share_picture == Some(id),
        })
    }

    /// Other content for a file that websites show is as good as publishing.
    async fn may_change(access: &ProjectAccess, id: MediaId) -> Result<Self, Error> {
        access.may_change(Permission::MediaReplace).await?;
        let mut db = access.db_to_change().await?;
        let seen = Self::of(&mut db, id).await?;
        drop(db);
        for kind in &seen.live_in {
            access.may_publish(*kind).await?;
        }
        if seen.is_share_picture {
            access.may(Permission::SettingsUpdate).await?;
        }
        Ok(seen)
    }

    /// The caller holds the file, so nobody publishes it from here on.
    async fn is_still(&self, db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
        if *self == Self::of(db, id).await? {
            return Ok(());
        }
        Err(Error::Conflict(
            "changed_meanwhile",
            "Someone published this file or took it offline just now. Try again.",
        ))
    }
}

/// Puts the content of the file aside, and says when it will be erased.
async fn keep(access: &ProjectAccess, db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    let (version, erase_at) = versions::keep(db, id, access.user()).await?;
    let task = Task::EraseVersion {
        project: db.project,
        version,
    };
    outbox::add_task(db, task, Some(erase_at)).await
}

/// Give a file the content of an upload that was started with `replaces`. Entries keep showing the file,
/// and websites get a new address with their next request. What it held before stays for 30 days.
///
/// Needs `media.replace`. For a file that websites show it also needs the right to publish there,
/// and for the picture that links show, `project.settings.update`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/replace", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), request_body = ReplaceMedia, responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`not_ready`: the upload is not checked yet, or it was refused. `other_kind`: a picture takes only a picture, and so on. `changed_meanwhile`, `files_not_ready` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `with` can be `unknown`")
))]
pub async fn replace(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
    Json(input): Json<ReplaceMedia>,
) -> Result<Json<Media>, Error> {
    let seen = Seen::may_change(&access, id).await?;
    let row = moves::with_copies(
        &app.database,
        app.storage.as_ref(),
        access.project.id,
        moves::FOR_A_PERSON,
        || replace_once(&access, &seen, id, input.with),
    )
    .await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

async fn replace_once(
    access: &ProjectAccess,
    seen: &Seen,
    id: MediaId,
    with: MediaId,
) -> Result<Row, Error> {
    let mut db = access.db_to_change().await?;
    let mut rows = store::hold_some(&mut db, &[id.0, with.0]).await?;
    let at = |rows: &[Row], id| rows.iter().position(|row| row.id == id);
    let old = at(&rows, id).map(|at| rows.swap_remove(at));
    let old = old.filter(Row::is_usable).ok_or(Error::NotFound)?;
    let new = rows.pop().filter(|new| new.replaces == Some(id));
    let new = new.ok_or_else(|| Error::InvalidFields(vec![("with", "unknown")]))?;
    if new.state != MediaState::Ready {
        return Err(Error::Conflict(
            "not_ready",
            "The new file is not checked yet, or it was refused.",
        ));
    }
    if new.stored.kind != old.stored.kind {
        return Err(Error::Conflict(
            "other_kind",
            "The new file is of another kind. A picture takes only a picture, a video only a video.",
        ));
    }
    seen.is_still(&mut db, id).await?;
    let new = if old.stored.visibility == Visibility::Public {
        moves::open(&mut db, &[with.0]).await?;
        store::read(&mut db, with).await?.ok_or(Error::Internal)?
    } else {
        new
    };
    keep(access, &mut db, id).await?;
    versions::take_from_upload(&mut db, id, &new).await?;
    store::delete(&mut db, with).await?;
    access
        .record(&mut db, Action::MediaReplaced, ("media", id.0))
        .await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::Internal)?;
    db.commit().await?;
    Ok(row)
}

/// What a file held in the last 30 days, the newest first.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/{media_id}/versions", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = FileVersions),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Json<FileVersions>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let versions = versions::of(&mut db, id).await?;
    let storage = app.storage.as_deref();
    Ok(Json(FileVersions {
        versions: versions
            .into_iter()
            .map(|version| version.shown(storage))
            .collect(),
    }))
}

/// Give a file back what it held before. What it holds now becomes an earlier version.
///
/// Needs the same rights as `replace`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/versions/{version_id}/restore", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path), ("version_id" = FileVersionId, Path)), responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`changed_meanwhile`, `files_not_ready` or `project_archived`")
))]
pub async fn restore(
    State(app): State<App>,
    access: ProjectAccess,
    Path(path): Path<(String, String, String)>,
) -> Result<Json<Media>, Error> {
    let (id, version) = ids(path)?;
    let seen = Seen::may_change(&access, id).await?;
    let row = moves::with_copies(
        &app.database,
        app.storage.as_ref(),
        access.project.id,
        moves::FOR_A_PERSON,
        || restore_once(&access, &seen, id, version),
    )
    .await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

async fn restore_once(
    access: &ProjectAccess,
    seen: &Seen,
    id: MediaId,
    version: FileVersionId,
) -> Result<Row, Error> {
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?;
    let row = row.filter(Row::is_usable).ok_or(Error::NotFound)?;
    let old = versions::read(&mut db, id, version).await?;
    let old = old.ok_or(Error::NotFound)?;
    seen.is_still(&mut db, id).await?;
    if row.stored.visibility == Visibility::Public {
        moves::open_version(&mut db, &old).await?;
    }
    keep(access, &mut db, id).await?;
    versions::take_from_version(&mut db, id, version).await?;
    versions::delete(&mut db, version).await?;
    access
        .record(&mut db, Action::MediaVersionRestored, ("media", id.0))
        .await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::Internal)?;
    db.commit().await?;
    Ok(row)
}

/// Erase an earlier version now. If its address was public, it ends. This cannot be undone.
///
/// Needs `media.delete`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/media/{media_id}/versions/{version_id}", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path), ("version_id" = FileVersionId, Path)), responses(
    (status = 204),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn erase(
    access: ProjectAccess,
    Path(path): Path<(String, String, String)>,
) -> Result<StatusCode, Error> {
    let (id, version) = ids(path)?;
    access.may_change(Permission::MediaDelete).await?;
    let mut db = access.db_to_change().await?;
    store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    let old = versions::read(&mut db, id, version).await?;
    let old = old.ok_or(Error::NotFound)?;
    versions::delete(&mut db, version).await?;
    service::erase(&mut db, &[old.stored]).await?;
    access
        .record(&mut db, Action::MediaVersionErased, ("media", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The newest 50 changes of a file.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/{media_id}/activity", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = MediaActivity),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn activity(
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Json<MediaActivity>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    let events = audit::of_media(&mut db, id, EVENTS).await?;
    Ok(Json(MediaActivity { events }))
}
