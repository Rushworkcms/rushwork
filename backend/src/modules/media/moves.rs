//! A checked file lies either in the private bucket or in the public one. Nothing outside the database changes
//! inside a transaction, so going from one to the other takes three steps:
//!
//! 1. `copy` puts a copy into a folder of the other bucket that was never used, and notes it in `media_moves`.
//! 2. The transaction that publishes, opens or closes the file takes that note and switches the row to the new folder.
//!    It also asks the worker to erase the old files.
//! 3. A copy that no transaction took is erased after an hour.
//!
//! So a transaction that finds no copy fails with `Error::NeedsMove`. Its caller copies and does it once more.

use std::{sync::Arc, time::Duration};

use futures_util::{StreamExt, stream};
use rand::{TryRng, rngs::SysRng};
use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::{
    dto::{MediaKind, Visibility},
    service,
    store::{self, Row, Stored},
    versions::{self, Version},
};
use crate::{
    error::Error,
    modules::projects::{
        access::ProjectDb,
        ids::{FileVersionId, MediaId, ProjectId},
    },
    storage::{Bucket, Storage},
    workers::outbox::{self, Task},
};

/// While somebody waits for the answer. The copies go on afterwards, so the next try finds them.
pub const FOR_A_PERSON: Duration = Duration::from_secs(10);
/// Shorter than the time a worker holds a job.
pub const FOR_THE_WORKER: Duration = Duration::from_secs(90);
pub const FOR_A_RELEASE: Duration = Duration::from_secs(8 * 60);
const AT_ONCE: usize = 4;

/// Hard to guess, because a public file is open to everyone who knows its address.
pub fn new_folder() -> Result<String, Error> {
    let mut random = [0u8; 16];
    SysRng
        .try_fill_bytes(&mut random)
        .map_err(|_| Error::Internal)?;
    Ok(random.iter().map(|byte| format!("{byte:02x}")).collect())
}

const fn other(visibility: Visibility) -> Visibility {
    match visibility {
        Visibility::Private => Visibility::Public,
        Visibility::Public => Visibility::Private,
    }
}

/// Notes the copy before it is made, so nothing can lie in a bucket that nobody knows of.
async fn note(db: &mut ProjectDb, old: &Stored) -> Result<Option<Stored>, Error> {
    let new = Stored {
        visibility: other(old.visibility),
        folder: new_folder()?,
        ..old.clone()
    };
    let files: Vec<String> = new.files().into_iter().map(|(file, _)| file).collect();
    let ends_at: Option<OffsetDateTime> = sqlx::query_scalar(
        "insert into media_moves (project_id, folder, from_folder, public, files, ends_at)
         select $1, $2, $3, $4, $5, now() + interval '1 hour'
         where not exists (select 1 from media_moves
                           where project_id = $1 and from_folder = $3 and copied and ends_at > now() + interval '5 minutes')
         returning ends_at",
    )
    .bind(db.project)
    .bind(&new.folder)
    .bind(&old.folder)
    .bind(new.visibility == Visibility::Public)
    .bind(files)
    .fetch_optional(&mut **db)
    .await?;
    let Some(ends_at) = ends_at else {
        return Ok(None);
    };
    let task = Task::EndMove {
        project: db.project,
        folder: new.folder.clone(),
    };
    outbox::add_task(db, task, Some(ends_at)).await?;
    Ok(Some(new))
}

async fn copy_one(
    database: PgPool,
    storage: Arc<Storage>,
    (old, new): (Stored, Stored),
) -> Result<(), Error> {
    let download = old.kind == Some(MediaKind::File);
    let pairs = old.files().into_iter().zip(new.files());
    for ((from, content_type), (to, _)) in pairs {
        storage
            .copy(
                (old.bucket(), &from),
                (new.bucket(), &to),
                &content_type,
                download,
            )
            .await?;
    }
    let mut db = ProjectDb::open(&database, old.project_id).await?;
    sqlx::query("update media_moves set copied = true where project_id = $1 and folder = $2")
        .bind(db.project)
        .bind(&new.folder)
        .execute(&mut *db)
        .await?;
    db.commit().await
}

/// Step 1, for files that are in the wrong bucket.
pub async fn copy(
    database: &PgPool,
    storage: Option<&Arc<Storage>>,
    project: ProjectId,
    files: Vec<Stored>,
    patience: Duration,
) -> Result<(), Error> {
    let storage = storage.ok_or(Error::Unavailable)?.clone();
    let mut db = ProjectDb::open(database, project).await?;
    let mut pairs = Vec::new();
    for old in files {
        pairs.extend(note(&mut db, &old).await?.map(|new| (old, new)));
    }
    db.commit().await?;
    let database = database.clone();
    let work = tokio::spawn(async move {
        let copies = pairs
            .into_iter()
            .map(|pair| copy_one(database.clone(), storage.clone(), pair));
        let mut copies = stream::iter(copies).buffer_unordered(AT_ONCE);
        let mut result = Ok(());
        while let Some(done) = copies.next().await {
            result = result.and(done);
        }
        result
    });
    match tokio::time::timeout(patience, work).await {
        Ok(Ok(result)) => result,
        Ok(Err(_)) => Err(Error::Internal),
        Err(_) => Err(Error::NeedsMove(Vec::new())),
    }
}

/// Runs a transaction, and once more after the copies it asked for are there.
pub async fn with_copies<T, F>(
    database: &PgPool,
    storage: Option<&Arc<Storage>>,
    project: ProjectId,
    patience: Duration,
    attempt: impl Fn() -> F,
) -> Result<T, Error>
where
    F: Future<Output = Result<T, Error>>,
{
    match attempt().await {
        Err(Error::NeedsMove(ids)) => {
            copy_all(database, storage, project, &ids, patience).await?;
            attempt().await
        }
        other => other,
    }
}

/// Step 1 for whatever a transaction asked for with `Error::NeedsMove`.
pub async fn copy_all(
    database: &PgPool,
    storage: Option<&Arc<Storage>>,
    project: ProjectId,
    ids: &[Uuid],
    patience: Duration,
) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let rows = store::some(&mut db, ids).await?;
    let mut files = Vec::new();
    for row in rows {
        // Private files go out alone. Public ones are closed together with their earlier versions.
        if row.stored.visibility == Visibility::Public {
            files.extend(
                versions::public(&mut db, row.id)
                    .await?
                    .into_iter()
                    .map(|(_, stored)| stored),
            );
        }
        files.push(row.stored);
    }
    files.extend(versions::private(&mut db, ids).await?);
    drop(db);
    copy(database, storage, project, files, patience).await
}

enum Owner {
    File(MediaId),
    Version(FileVersionId),
}

/// Step 2. Returns false when there is no copy.
async fn switch(db: &mut ProjectDb, owner: Owner, old: &Stored) -> Result<bool, Error> {
    let public = old.visibility == Visibility::Private;
    let folder: Option<String> = sqlx::query_scalar(
        "delete from media_moves where project_id = $1 and folder =
             (select folder from media_moves where project_id = $1 and from_folder = $2 and public = $3 and copied and ends_at > now()
              order by ends_at desc limit 1)
         returning folder",
    )
    .bind(db.project)
    .bind(&old.folder)
    .bind(public)
    .fetch_optional(&mut **db)
    .await?;
    let Some(folder) = folder else {
        return Ok(false);
    };
    let (text, id) = match owner {
        Owner::File(id) => (
            "update media set visibility = $3, folder = $4 where project_id = $1 and id = $2",
            id.0,
        ),
        Owner::Version(id) => (
            "update media_versions set visibility = $3, folder = $4 where project_id = $1 and id = $2",
            id.0,
        ),
    };
    sqlx::query(text)
        .bind(db.project)
        .bind(id)
        .bind(other(old.visibility))
        .bind(folder)
        .execute(&mut **db)
        .await?;
    service::erase(db, std::slice::from_ref(old)).await?;
    Ok(true)
}

/// Makes these files public, for content that goes to a website or for the picture that links show.
/// Files that are public already stay as they are.
pub async fn open(db: &mut ProjectDb, ids: &[Uuid]) -> Result<(), Error> {
    let private: Vec<Uuid> = sqlx::query_scalar(
        "select id from media where project_id = $1 and id = any($2) and visibility = 'private' order by id for no key update",
    )
    .bind(db.project)
    .bind(ids)
    .fetch_all(&mut **db)
    .await?;
    if private.is_empty() {
        return Ok(());
    }
    let mut missing = Vec::new();
    for row in store::some(db, &private).await? {
        if !switch(db, Owner::File(row.id), &row.stored).await? {
            missing.push(row.id.0);
        }
    }
    if missing.is_empty() {
        Ok(())
    } else {
        Err(Error::NeedsMove(missing))
    }
}

/// The same for an earlier version that a public file gets back.
pub async fn open_version(db: &mut ProjectDb, version: &Version) -> Result<(), Error> {
    if version.stored.visibility == Visibility::Public
        || switch(db, Owner::Version(version.id), &version.stored).await?
    {
        return Ok(());
    }
    Err(Error::NeedsMove(vec![version.id.0]))
}

/// Closes the address of a file and of its earlier versions. The caller holds the row.
pub async fn close(db: &mut ProjectDb, row: &Row) -> Result<(), Error> {
    let mut done = true;
    if row.stored.visibility == Visibility::Public {
        done = switch(db, Owner::File(row.id), &row.stored).await?;
    }
    for (id, stored) in versions::public(db, row.id).await? {
        done = switch(db, Owner::Version(id), &stored).await? && done;
    }
    if done {
        Ok(())
    } else {
        Err(Error::NeedsMove(vec![row.id.0]))
    }
}

/// Step 3.
pub async fn end(database: &PgPool, project: ProjectId, folder: &str) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let left: Option<(Vec<String>, bool)> = sqlx::query_as(
        "delete from media_moves where project_id = $1 and folder = $2 returning files, public",
    )
    .bind(project)
    .bind(folder)
    .fetch_optional(&mut *db)
    .await?;
    if let Some((files, public)) = left {
        let bucket = if public {
            Bucket::Public
        } else {
            Bucket::Private
        };
        service::erase_keys(&mut db, bucket, files).await?;
    }
    db.commit().await
}

/// What the copies of a project left in the storage, for the day it is erased.
pub async fn all(db: &mut ProjectDb) -> Result<Vec<(Bucket, Vec<String>)>, Error> {
    let rows: Vec<(Vec<String>, bool)> =
        sqlx::query_as("select files, public from media_moves where project_id = $1")
            .bind(db.project)
            .fetch_all(&mut **db)
            .await?;
    let bucket = |public| {
        if public {
            Bucket::Public
        } else {
            Bucket::Private
        }
    };
    Ok(rows
        .into_iter()
        .map(|(files, public)| (bucket(public), files))
        .collect())
}
