//! Folders and the trash.

use axum::{Json, extract::State, http::StatusCode};
use time::OffsetDateTime;

use super::{
    dto::{Folder, Media, MediaState, MediaTree, SaveFolder, Visibility},
    folders::{self, Tree},
    handlers, service,
    store::{self, Row},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    modules::{
        audit::Action,
        content,
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{FolderId, MediaId},
            permission::Permission,
            settings,
        },
    },
    workers::outbox::{self, Task},
};

/// The picture is held, and saving the settings holds it too, so nobody chooses it from here on.
pub(super) async fn not_share_picture(db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    if settings::website(db).await?.share_picture == Some(id) {
        return Err(Error::Conflict(
            "is_share_picture",
            "The website defaults use this picture. Choose another one there first.",
        ));
    }
    Ok(())
}

/// The caller holds the row.
pub(super) async fn into_trash(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    row: &Row,
) -> Result<(), Error> {
    if !row.is_usable() {
        return Err(Error::NotFound);
    }
    if !content::entries::uses_of_media(db, row.id)
        .await?
        .is_empty()
    {
        return Err(Error::Conflict(
            "in_use",
            "Entries show this file. Take it out of them first.",
        ));
    }
    not_share_picture(db, row.id).await?;
    // The address of an earlier version closes with the file too.
    let versions = super::versions::public(db, row.id).await?;
    let public = row.stored.visibility == Visibility::Public || !versions.is_empty();
    let visibility = if public {
        Visibility::Public
    } else {
        Visibility::Private
    };
    let erase_at = store::into_trash(db, row.id, Some(access.user())).await?;
    service::after_trash(db, row.id, visibility, erase_at).await?;
    let target = ("media", row.id.0);
    access.record(db, Action::MediaDeleted, target).await
}

/// The caller holds the row.
pub(super) async fn out_of_trash(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    row: &Row,
) -> Result<(), Error> {
    if row.deleted_at.is_none() {
        return Err(Error::NotFound);
    }
    if row.state != MediaState::Ready {
        return Err(Error::Conflict(
            "infected",
            "The virus scanner found something in this file, so it stays in the trash.",
        ));
    }
    store::out_of_trash(db, row.id).await?;
    let target = ("media", row.id.0);
    access.record(db, Action::MediaRestored, target).await
}

/// The caller holds the row.
pub(super) async fn erase(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    row: &Row,
) -> Result<(), Error> {
    if row.deleted_at.is_none() {
        return Err(Error::NotFound);
    }
    service::erase_row(db, row).await?;
    let target = ("media", row.id.0);
    access.record(db, Action::MediaErased, target).await
}

/// Forgets an upload that led to nothing yet, with whatever was sent of it.
pub(super) async fn stop_upload(db: &mut ProjectDb, row: &Row) -> Result<(), Error> {
    store::delete(db, row.id).await?;
    service::erase(db, std::slice::from_ref(&row.stored)).await?;
    let task = Task::DropUpload {
        project: db.project,
        media: row.id,
        upload: row.upload_id.clone(),
    };
    outbox::add_task(db, task, None).await
}

/// Take a file out of the trash. It is private from now on, until it is published or opened again.
///
/// Needs `media.delete`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/restore", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`infected` or `project_archived`")
))]
pub async fn restore(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Json<Media>, Error> {
    access.may_change(Permission::MediaDelete).await?;
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    out_of_trash(&access, &mut db, &row).await?;
    let row = store::read(&mut db, id).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

/// Erase a file in the trash now, with its earlier versions. This cannot be undone.
///
/// Needs `media.delete`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/erase", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 204),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Also for a file that is not in the trash"),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn erase_now(access: ProjectAccess, Id(id): Id<MediaId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::MediaDelete).await?;
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?.ok_or(Error::NotFound)?;
    erase(&access, &mut db, &row).await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Look for viruses in a file again, for example one from before this server had a scanner.
/// `scanned_at` tells when it found nothing. A file with a virus goes to the trash and no website gets it any more.
///
/// Needs `media.edit`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/{media_id}/scan", tag = "Media", params(("project" = String, Path), ("media_id" = MediaId, Path)), responses(
    (status = 200, body = Media),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`no_scanner` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn scan(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MediaId>,
) -> Result<Json<Media>, Error> {
    use crate::middleware::limiter::HOUR;
    access.may_change(Permission::MediaEdit).await?;
    if app.settings.scanner.is_none() {
        return Err(Error::Conflict(
            "no_scanner",
            "This server has no virus scanner.",
        ));
    }
    app.limit("scan", &access.user().0.to_string(), 120, HOUR)
        .await?;
    let mut db = access.db_to_change().await?;
    let row = store::hold(&mut db, id).await?;
    let mut row = row.filter(Row::is_usable).ok_or(Error::NotFound)?;
    if row.waits_since.is_none() {
        store::wait_for_scanner(&mut db, id).await?;
        let project = db.project;
        outbox::add_task(&mut db, Task::ScanMedia { project, media: id }, None).await?;
        row.waits_since = Some(OffsetDateTime::now_utc());
    }
    db.commit().await?;
    Ok(Json(row.shown(app.storage.as_deref())))
}

/// All folders, the tags in use, and how many files there are.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/folders", tag = "Media", params(("project" = String, Path)), responses(
    (status = 200, body = MediaTree),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn tree(access: ProjectAccess) -> Result<Json<MediaTree>, Error> {
    access.may(Permission::ContentRead).await?;
    let mut db = access.db().await?;
    Ok(Json(MediaTree {
        folders: folders::all(&mut db).await?,
        counts: store::counts(&mut db).await?,
        tags: store::tags(&mut db).await?,
    }))
}

fn folder_name(text: &str) -> Result<String, &'static str> {
    let name = handlers::name(text)?;
    if name.chars().count() > 80 {
        return Err("too_long");
    }
    Ok(name)
}

fn check(tree: &Tree, id: Option<FolderId>, input: &SaveFolder) -> Result<String, Error> {
    let mut form = Form::default();
    let Some(name) = form.read("name", folder_name(&input.name)) else {
        return Err(form.refuse());
    };
    tree.fits(id, input.parent, &name)
        .map_err(|problem| Error::InvalidFields(vec![problem]))?;
    Ok(name)
}

/// Add a folder. A project has at most 500, and at most 8 inside each other.
///
/// Needs `media.edit`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/folders", tag = "Media", params(("project" = String, Path)), request_body = SaveFolder, responses(
    (status = 201, body = Folder),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`too_many_folders` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `name` can be `taken`, and `parent` can be `unknown` or `too_deep`")
))]
pub async fn add_folder(
    access: ProjectAccess,
    Json(input): Json<SaveFolder>,
) -> Result<(StatusCode, Json<Folder>), Error> {
    access.may_change(Permission::MediaEdit).await?;
    // Alone, so two requests can neither make a circle together nor take the same name.
    let mut db = access.db_to_count().await?;
    let all = folders::all(&mut db).await?;
    if all.len() >= folders::MOST {
        return Err(Error::Conflict(
            "too_many_folders",
            "This project has 500 folders. Delete one first.",
        ));
    }
    let name = check(&Tree::new(&all), None, &input)?;
    let id = folders::add(&mut db, &name, input.parent, access.user()).await?;
    let target = ("media_folder", id.0);
    access
        .record(&mut db, Action::FolderCreated, target)
        .await?;
    db.commit().await?;
    let folder = Folder {
        id,
        parent: input.parent,
        name,
        files: 0,
    };
    Ok((StatusCode::CREATED, Json(folder)))
}

/// Rename a folder, or move it with everything in it. The addresses of files stay.
///
/// Needs `media.edit`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/media/folders/{folder_id}", tag = "Media", params(("project" = String, Path), ("folder_id" = FolderId, Path)), request_body = SaveFolder, responses(
    (status = 200, body = Folder),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `name` can be `taken`, and `parent` can be `unknown`, `too_deep` or `inside_itself`")
))]
pub async fn change_folder(
    access: ProjectAccess,
    Id(id): Id<FolderId>,
    Json(input): Json<SaveFolder>,
) -> Result<Json<Folder>, Error> {
    access.may_change(Permission::MediaEdit).await?;
    let mut db = access.db_to_count().await?;
    let all = folders::all(&mut db).await?;
    let tree = Tree::new(&all);
    let old = all.into_iter().find(|folder| folder.id == id);
    let old = old.ok_or(Error::NotFound)?;
    let name = check(&tree, Some(id), &input)?;
    folders::change(&mut db, id, &name, input.parent).await?;
    let target = ("media_folder", id.0);
    access
        .record(&mut db, Action::FolderChanged, target)
        .await?;
    db.commit().await?;
    Ok(Json(Folder {
        id,
        parent: input.parent,
        name,
        files: old.files,
    }))
}

/// Delete a folder. The files and folders in it move up to the one above, so nothing is lost.
///
/// Needs `media.edit`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/media/folders/{folder_id}", tag = "Media", params(("project" = String, Path), ("folder_id" = FolderId, Path)), responses(
    (status = 204),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`same_name_above`: a folder in it has the name of one next to it. `project_archived`")
))]
pub async fn delete_folder(
    access: ProjectAccess,
    Id(id): Id<FolderId>,
) -> Result<StatusCode, Error> {
    access.may_change(Permission::MediaEdit).await?;
    let mut db = access.db_to_count().await?;
    let tree = Tree::new(&folders::all(&mut db).await?);
    let parent = tree.of(id).ok_or(Error::NotFound)?;
    if !tree.can_go(id) {
        return Err(Error::Conflict(
            "same_name_above",
            "A folder in it has the same name as one in the folder above. Rename one of them first.",
        ));
    }
    folders::delete(&mut db, id, parent).await?;
    let target = ("media_folder", id.0);
    access
        .record(&mut db, Action::FolderDeleted, target)
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
