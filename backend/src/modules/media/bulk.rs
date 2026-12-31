//! One change for many files, and many files in one download.

use std::{collections::BTreeSet, sync::Arc};

use axum::{
    Json,
    body::{Body, Bytes},
    extract::{Query, State},
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use futures_util::stream;
use tokio::sync::mpsc;
use uuid::Uuid;

use super::{
    dto::{Bulk, BulkAction, BulkRefusal, BulkResult, ZipQuery},
    folders, handlers, organize,
    store::{self, Row},
    zip::{self, TooLarge, Zip},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    middleware::limiter::HOUR,
    modules::{
        audit::Action,
        projects::{
            access::{ProjectAccess, ProjectDb},
            permission::Permission,
        },
    },
    storage::{Storage, saved_as},
};

const MOST: usize = 100;
const MOST_TAGS: usize = 20;
/// The storage may take its time for each piece, and not for a whole file: that one goes only as fast as the browser takes it.
const PIECE: u64 = 4 * 1024 * 1024;

/// Change up to 100 files at once. What cannot be done with one of them is told for that one, and the others go through.
///
/// Needs `media.edit`, or `media.delete` for `trash`, `restore` and `erase`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/media/bulk", tag = "Media", params(("project" = String, Path)), request_body = Bulk, responses(
    (status = 200, body = BulkResult),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. `ids` can be `required` or `too_many`, `folder` can be `unknown`, and `tags` can be `required`, `too_many` or `invalid_tag`")
))]
pub async fn change(
    access: ProjectAccess,
    Json(input): Json<Bulk>,
) -> Result<Json<BulkResult>, Error> {
    access
        .may_change(match input.action {
            BulkAction::Move | BulkAction::AddTags | BulkAction::RemoveTags => {
                Permission::MediaEdit
            }
            BulkAction::Trash | BulkAction::Restore | BulkAction::Erase => Permission::MediaDelete,
        })
        .await?;
    let ids: BTreeSet<Uuid> = input.ids.iter().map(|id| id.0).collect();
    let refuse = |field, problem| Err(Error::InvalidFields(vec![(field, problem)]));
    if ids.is_empty() {
        return refuse("ids", "required");
    }
    if ids.len() > MOST {
        return refuse("ids", "too_many");
    }
    let tags = match handlers::tags(&input.tags) {
        Ok(tags) => tags,
        Err(problem) => return refuse("tags", problem),
    };
    let tagging = matches!(input.action, BulkAction::AddTags | BulkAction::RemoveTags);
    if tagging && tags.is_empty() {
        return refuse("tags", "required");
    }

    let mut db = access.db_to_change().await?;
    if let (BulkAction::Move, Some(folder)) = (input.action, input.folder)
        && !folders::exists(&mut db, folder).await?
    {
        return refuse("folder", "unknown");
    }
    let ids: Vec<Uuid> = ids.into_iter().collect();
    let rows = store::hold_some(&mut db, &ids).await?;
    let mut result = BulkResult {
        done: Vec::new(),
        refused: Vec::new(),
    };
    let found: BTreeSet<Uuid> = rows.iter().map(|row| row.id.0).collect();
    result.refused.extend(
        ids.iter()
            .filter(|id| !found.contains(id))
            .map(|id| BulkRefusal {
                id: (*id).into(),
                problem: "not_found",
            }),
    );
    for row in rows {
        match one(&access, &mut db, &input, &tags, &row).await {
            Ok(()) => result.done.push(row.id),
            Err(error @ (Error::Internal | Error::Unavailable)) => return Err(error),
            Err(error) => result.refused.push(BulkRefusal {
                id: row.id,
                problem: error.parts().1,
            }),
        }
    }
    db.commit().await?;
    Ok(Json(result))
}

/// Refuses before it changes anything, because the others go through in the same transaction.
async fn one(
    access: &ProjectAccess,
    db: &mut ProjectDb,
    input: &Bulk,
    tags: &[String],
    row: &Row,
) -> Result<(), Error> {
    let target = ("media", row.id.0);
    match input.action {
        BulkAction::Trash => return organize::into_trash(access, db, row).await,
        BulkAction::Restore => return organize::out_of_trash(access, db, row).await,
        BulkAction::Erase => return organize::erase(access, db, row).await,
        BulkAction::Move | BulkAction::AddTags | BulkAction::RemoveTags => {}
    }
    if !row.is_usable() {
        return Err(Error::NotFound);
    }
    if input.action == BulkAction::Move {
        if row.folder_id == input.folder {
            return Ok(());
        }
        store::move_to(db, &[row.id.0], input.folder).await?;
        return access.record(db, Action::MediaMoved, target).await;
    }
    let mut all: BTreeSet<&String> = row.tags.iter().collect();
    for tag in tags {
        if input.action == BulkAction::AddTags {
            all.insert(tag);
        } else {
            all.remove(tag);
        }
    }
    if all.len() > MOST_TAGS {
        return Err(Error::Conflict(
            "too_many_tags",
            "A file has at most 20 tags.",
        ));
    }
    let all: Vec<String> = all.into_iter().cloned().collect();
    if all == row.tags {
        return Ok(());
    }
    store::set_tags(db, row.id, &all).await?;
    access.record(db, Action::MediaChanged, target).await
}

/// Save up to 100 files on a computer as one ZIP, together at most 2 GB.
///
/// Needs `content.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/media/zip", tag = "Media", params(("project" = String, Path), ZipQuery), responses(
    (status = 200, description = "The ZIP", content_type = "application/zip"),
    (status = 400, body = ErrorBody),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody, description = "Also when one of the files is not there"),
    (status = 409, body = ErrorBody, description = "`no_storage` or `too_large_together`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn download(
    State(app): State<App>,
    access: ProjectAccess,
    Query(query): Query<ZipQuery>,
) -> Result<Response, Error> {
    access.may(Permission::ContentRead).await?;
    let storage = app.storage.clone().ok_or_else(handlers::no_storage)?;
    let ids: BTreeSet<Uuid> = store::ids_of(&query.ids, MOST)?.into_iter().collect();
    app.limit("zip", &access.user().0.to_string(), 30, HOUR)
        .await?;
    let ids: Vec<Uuid> = ids.into_iter().collect();
    let mut db = access.db().await?;
    let mut rows = store::some(&mut db, &ids).await?;
    drop(db);
    rows.retain(Row::is_usable);
    if rows.len() != ids.len() {
        return Err(Error::NotFound);
    }
    if rows.iter().map(|row| row.bytes).sum::<i64>() > zip::MOST_BYTES {
        return Err(Error::Conflict(
            "too_large_together",
            "These files are larger than 2 GB together. Choose fewer.",
        ));
    }

    // Two pieces wait at most, so a slow connection does not fill the memory.
    let (sender, mut receiver) = mpsc::channel(2);
    tokio::spawn(async move {
        if pack(&storage, rows, &sender).await.is_err() {
            // Ends the connection before its time, so the browser says that the download failed.
            let _ = sender.send(Err(std::io::Error::other("stopped"))).await;
        }
    });
    let body = Body::from_stream(stream::poll_fn(move |context| receiver.poll_recv(context)));
    let name = saved_as(&format!("{}.zip", access.project.slug));
    let name = HeaderValue::from_str(&name).map_err(|_| Error::Internal)?;
    let headers = [
        (
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/zip"),
        ),
        (header::CONTENT_DISPOSITION, name),
        (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
    ];
    Ok((StatusCode::OK, headers, body).into_response())
}

struct Stopped;

impl From<TooLarge> for Stopped {
    fn from(_: TooLarge) -> Self {
        Self
    }
}

async fn pack(
    storage: &Arc<Storage>,
    rows: Vec<Row>,
    sender: &mpsc::Sender<Result<Bytes, std::io::Error>>,
) -> Result<(), Stopped> {
    let send = async |bytes: Bytes| sender.send(Ok(bytes)).await.map_err(|_| Stopped);
    let mut zip = Zip::default();
    for row in rows {
        let extension = row.stored.extension.as_deref().ok_or(Stopped)?;
        let key = row.stored.file(None, extension);
        send(zip.start(&row.save_as())?.into()).await?;
        let mut from = 0;
        loop {
            let piece = storage.part(row.stored.bucket(), &key, from, PIECE).await;
            let piece = piece.map_err(|_| Stopped)?;
            zip.add(&piece.bytes)?;
            from += u64::try_from(piece.bytes.len()).map_err(|_| Stopped)?;
            let empty = piece.bytes.is_empty();
            send(piece.bytes.into()).await?;
            if from >= piece.total {
                break;
            }
            if empty {
                return Err(Stopped);
            }
        }
        send(zip.end()?.into()).await?;
    }
    send(zip.finish()?.into()).await
}
