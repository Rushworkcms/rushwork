//! What a file held before it was replaced. Kept for 30 days.

use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    dto::FileVersion,
    store::{Row, Stored},
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{FileVersionId, MediaId},
        },
    },
    storage::Storage,
};

#[derive(sqlx::FromRow)]
pub struct Version {
    #[sqlx(flatten)]
    pub stored: Stored,
    pub id: FileVersionId,
    pub media_id: MediaId,
    pub bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub uploaded_at: OffsetDateTime,
    pub uploaded_by: Option<String>,
    pub replaced_at: OffsetDateTime,
    pub replaced_by: Option<String>,
    pub erase_at: OffsetDateTime,
}

impl Version {
    pub fn shown(self, storage: Option<&Storage>) -> FileVersion {
        let stored = self.stored;
        let extension = stored.extension.as_deref().unwrap_or_default();
        let key = stored.file(None, extension);
        FileVersion {
            id: self.id,
            url: storage.map(|storage| storage.read_address(stored.bucket(), &key, None)),
            visibility: stored.visibility,
            bytes: self.bytes,
            content_type: stored.content_type,
            width: self.width,
            height: self.height,
            uploaded_at: self.uploaded_at,
            uploaded_by: self.uploaded_by,
            replaced_at: self.replaced_at,
            replaced_by: self.replaced_by,
            erase_at: self.erase_at,
        }
    }
}

macro_rules! versions {
    ($rest:literal) => {
        concat!(
            "select v.project_id, v.visibility, v.file_name, v.folder, v.extension, v.content_type, v.kind, v.sizes, v.poster, v.id, v.media_id,
                    v.bytes, v.width, v.height, v.uploaded_at, u.name as uploaded_by, v.replaced_at, r.name as replaced_by, v.erase_at
             from media_versions v left join actors u on u.id = v.uploaded_by left join actors r on r.id = v.replaced_by
             where v.project_id = $1 ",
            $rest
        )
    };
}

/// The newest first.
pub async fn of(db: &mut ProjectDb, media: MediaId) -> Result<Vec<Version>, Error> {
    let rows = sqlx::query_as(versions!(
        "and v.media_id = $2 order by v.replaced_at desc, v.id desc"
    ));
    Ok(rows
        .bind(db.project)
        .bind(media)
        .fetch_all(&mut **db)
        .await?)
}

/// The caller holds the file it belongs to.
pub async fn read(
    db: &mut ProjectDb,
    media: MediaId,
    id: FileVersionId,
) -> Result<Option<Version>, Error> {
    let row = sqlx::query_as(versions!("and v.media_id = $2 and v.id = $3"));
    Ok(row
        .bind(db.project)
        .bind(media)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn public(
    db: &mut ProjectDb,
    media: MediaId,
) -> Result<Vec<(FileVersionId, Stored)>, Error> {
    let rows: Vec<Version> = sqlx::query_as(versions!(
        "and v.media_id = $2 and v.visibility = 'public' order by v.id"
    ))
    .bind(db.project)
    .bind(media)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.stored)).collect())
}

/// Those of these IDs that are versions and private.
pub async fn private(db: &mut ProjectDb, ids: &[Uuid]) -> Result<Vec<Stored>, Error> {
    let rows: Vec<Version> = sqlx::query_as(versions!(
        "and v.id = any($2) and v.visibility = 'private' order by v.id"
    ))
    .bind(db.project)
    .bind(ids)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().map(|row| row.stored).collect())
}

/// Puts what the file holds now aside. Returns when that is erased.
pub async fn keep(
    db: &mut ProjectDb,
    media: MediaId,
    who: UserId,
) -> Result<(FileVersionId, OffsetDateTime), Error> {
    let id = FileVersionId::new();
    let at = sqlx::query_scalar(
        "insert into media_versions (project_id, id, media_id, visibility, file_name, folder, bytes, copy_bytes, kind, content_type, extension,
                                     width, height, sizes, seconds, poster, sha256, scanned_at, uploaded_at, uploaded_by, replaced_by, erase_at)
         select project_id, $3, id, visibility, file_name, folder, bytes, copy_bytes, kind, content_type, extension,
                width, height, sizes, seconds, poster, sha256, scanned_at, uploaded_at, uploaded_by, $4, now() + interval '30 days'
         from media where project_id = $1 and id = $2 returning erase_at",
    );
    let at = at
        .bind(db.project)
        .bind(media)
        .bind(id)
        .bind(who)
        .fetch_one(&mut **db)
        .await?;
    Ok((id, at))
}

/// Gives the file the content of an upload that was made for it. Its name, its texts and its address in entries stay.
pub async fn take_from_upload(
    db: &mut ProjectDb,
    media: MediaId,
    upload: &Row,
) -> Result<(), Error> {
    sqlx::query(
        "update media m set visibility = n.visibility, file_name = n.file_name, folder = n.folder, bytes = n.bytes, copy_bytes = n.copy_bytes,
             content_type = n.content_type, extension = n.extension, width = n.width, height = n.height, sizes = n.sizes, seconds = n.seconds,
             poster = n.poster, sha256 = n.sha256, scanned_at = n.scanned_at, uploaded_at = n.uploaded_at, uploaded_by = n.uploaded_by,
             revision = m.revision + 1
         from media n where m.project_id = $1 and m.id = $2 and n.project_id = $1 and n.id = $3",
    )
    .bind(db.project)
    .bind(media)
    .bind(upload.id)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn take_from_version(
    db: &mut ProjectDb,
    media: MediaId,
    version: FileVersionId,
) -> Result<(), Error> {
    sqlx::query(
        "update media m set visibility = n.visibility, file_name = n.file_name, folder = n.folder, bytes = n.bytes, copy_bytes = n.copy_bytes,
             content_type = n.content_type, extension = n.extension, width = n.width, height = n.height, sizes = n.sizes, seconds = n.seconds,
             poster = n.poster, sha256 = n.sha256, scanned_at = n.scanned_at, uploaded_at = n.uploaded_at, uploaded_by = n.uploaded_by,
             revision = m.revision + 1
         from media_versions n where m.project_id = $1 and m.id = $2 and n.project_id = $1 and n.id = $3",
    )
    .bind(db.project)
    .bind(media)
    .bind(version)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn delete(db: &mut ProjectDb, id: FileVersionId) -> Result<(), Error> {
    sqlx::query("delete from media_versions where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Takes it out when its 30 days are over.
pub async fn take_ended(db: &mut ProjectDb, id: FileVersionId) -> Result<Option<Stored>, Error> {
    let row = sqlx::query_as(
        "delete from media_versions where project_id = $1 and id = $2 and erase_at <= now()
         returning project_id, visibility, file_name, folder, extension, content_type, kind, sizes, poster",
    );
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}
