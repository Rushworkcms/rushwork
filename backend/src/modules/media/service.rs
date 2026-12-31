//! What the worker does with files.

use std::{sync::Arc, time::Duration as Wait};

use sqlx::PgPool;
use time::{Duration, OffsetDateTime};
use url::Url;

use super::{
    check::{self, Outcome},
    dto::{MediaState, Visibility},
    moves,
    scan::Verdict,
    store::{self, Row, Stored},
    versions,
};
use crate::{
    config::Limits,
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        projects::{
            self,
            access::ProjectDb,
            ids::{FileVersionId, MediaId, ProjectId},
        },
        usage,
    },
    storage::{Bucket, Storage},
    workers::outbox::{self, Task},
};

/// So that one job stays small.
const FILES_PER_JOB: usize = 500;
/// How soon the scanner is asked again when it did not answer. The longer it is silent, the longer the wait.
const ASK_AGAIN: (Duration, Duration) = (Duration::MINUTE, Duration::minutes(20));
/// The storage erases what lies in the bucket for uploads after ten days.
const LONGEST_WAIT: Duration = Duration::days(7);

/// What looking at a file needs.
pub struct Desk<'a> {
    pub database: &'a PgPool,
    pub storage: &'a Arc<Storage>,
    pub scanner: Option<&'a str>,
    pub probe: Option<&'a Url>,
    pub limits: &'a Limits,
}

impl Desk<'_> {
    async fn read(&self, project: ProjectId, id: MediaId) -> Result<Option<Row>, Error> {
        let mut db = ProjectDb::open(self.database, project).await?;
        store::read(&mut db, id).await
    }

    /// Run after an upload.
    pub async fn check(&self, project: ProjectId, id: MediaId) -> Result<(), Error> {
        let row = self.read(project, id).await?;
        let Some(row) = row.filter(|row| row.state == MediaState::Checking) else {
            return Ok(());
        };
        let outcome = check::look(self, &row).await?;
        let mut db = ProjectDb::open(self.database, project).await?;
        match outcome {
            Outcome::Refused(problem) => store::refuse(&mut db, id, problem).await?,
            Outcome::Waits => {
                let task = Task::CheckMedia { project, media: id };
                ask_again(&mut db, id, task).await?;
            }
            Outcome::Accepted(found) => {
                let new = Stored {
                    visibility: Visibility::Private,
                    extension: Some(found.extension.to_owned()),
                    content_type: Some(found.content_type.to_owned()),
                    kind: Some(found.kind),
                    sizes: found.sizes.clone(),
                    poster: found.poster,
                    ..row.stored
                };
                // The smaller copies of a picture were not known when the upload began. Two checks go one after the other.
                projects::store::hold_alone(&mut db).await?;
                let limits = usage::store::limits(&mut db, self.limits).await?;
                let used = store::bytes(&mut db).await? - row.bytes;
                let needed = found.bytes + found.copy_bytes;
                let full = limits
                    .bytes
                    .is_some_and(|most| used.saturating_add(needed) > most);
                if full {
                    store::refuse(&mut db, id, "storage_full").await?;
                }
                // Or it was deleted while the worker looked.
                if full || !store::accept(&mut db, id, &found).await? {
                    erase(&mut db, &[new]).await?;
                }
            }
        }
        db.commit().await
    }

    /// Looks for viruses in a file that is in use already. One that holds something goes to the trash, wherever it is shown.
    pub async fn scan(&self, project: ProjectId, id: MediaId) -> Result<(), Error> {
        let Some(row) = self.read(project, id).await?.filter(Row::is_usable) else {
            return Ok(());
        };
        if self.scanner.is_none() {
            let mut db = ProjectDb::open(self.database, project).await?;
            store::stop_waiting(&mut db, id).await?;
            return db.commit().await;
        }
        let verdict = check::scan_again(self, &row.stored).await?;
        let mut db = ProjectDb::open(self.database, project).await?;
        let held = store::hold(&mut db, id).await?;
        // It was replaced or moved meanwhile, so this was about something else.
        let same = |held: &Row| held.is_usable() && held.stored.folder == row.stored.folder;
        if !held.as_ref().is_some_and(same) {
            return Ok(());
        }
        match verdict {
            None => {
                let task = Task::ScanMedia { project, media: id };
                ask_again(&mut db, id, task).await?;
            }
            Some(Verdict::Clean) => store::scanned(&mut db, id, true).await?,
            // It was accepted before, and nothing is known against it. It keeps saying that nobody looked.
            Some(Verdict::NotScannable) => store::stop_waiting(&mut db, id).await?,
            Some(Verdict::Infected) => {
                store::scanned(&mut db, id, false).await?;
                let erase_at = store::into_trash(&mut db, id, None).await?;
                after_trash(&mut db, id, row.stored.visibility, erase_at).await?;
                let client = Client::on_the_server();
                let target = ("media", id.0);
                audit::record_in(&mut db, &client, Action::MediaInfected, None, target).await?;
            }
        }
        db.commit().await
    }
}

async fn ask_again(db: &mut ProjectDb, id: MediaId, task: Task) -> Result<(), Error> {
    tracing::warn!("The virus scanner did not answer. A file waits for it");
    if let Some(since) = store::wait_for_scanner(db, id).await? {
        let now = OffsetDateTime::now_utc();
        let silent: Duration = now - since;
        let wait = (silent / 4_i32).clamp(ASK_AGAIN.0, ASK_AGAIN.1);
        outbox::add_task(db, task, Some(now + wait)).await?;
    }
    Ok(())
}

/// What follows when a file goes to the trash.
pub async fn after_trash(
    db: &mut ProjectDb,
    id: MediaId,
    visibility: Visibility,
    erase_at: OffsetDateTime,
) -> Result<(), Error> {
    let project = db.project;
    if visibility == Visibility::Public {
        outbox::add_task(db, Task::HideMedia { project, media: id }, None).await?;
    }
    let task = Task::EraseMedia { project, media: id };
    outbox::add_task(db, task, Some(erase_at)).await
}

/// A day after the start of an upload: the place it was sent to is emptied, and an upload that led to nothing is forgotten.
pub async fn tidy(
    database: &PgPool,
    storage: &Storage,
    project: ProjectId,
    id: MediaId,
) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let mut parts = None;
    if let Some(row) = store::hold(&mut db, id).await? {
        let now = OffsetDateTime::now_utc();
        if row.state == MediaState::Checking
            && row.waits_since.is_some()
            && now - row.uploaded_at < LONGEST_WAIT
        {
            let task = Task::TidyUpload { project, media: id };
            outbox::add_task(&mut db, task, Some(now + Duration::DAY)).await?;
            return db.commit().await;
        }
        // New content for another file that nobody took is forgotten too. What is in the trash has its own time.
        let unused = row.state != MediaState::Ready || row.replaces.is_some();
        if unused && row.deleted_at.is_none() {
            store::delete(&mut db, id).await?;
            erase(&mut db, std::slice::from_ref(&row.stored)).await?;
        }
        parts = row.upload_id;
    }
    db.commit().await?;
    drop_upload(storage, project, id, parts.as_deref()).await
}

pub async fn drop_upload(
    storage: &Storage,
    project: ProjectId,
    id: MediaId,
    parts: Option<&str>,
) -> Result<(), Error> {
    let key = format!("{}/{}", project.0, id.0);
    if let Some(upload) = parts {
        storage.drop_parts(&key, upload).await?;
    }
    Ok(storage.delete(Bucket::Uploads, &key).await?)
}

/// Closes the public address of a file in the trash, and those of its earlier versions.
pub async fn hide(
    database: &PgPool,
    storage: &Arc<Storage>,
    project: ProjectId,
    id: MediaId,
) -> Result<(), Error> {
    for first in [true, false] {
        let mut db = ProjectDb::open(database, project).await?;
        let row = store::hold(&mut db, id).await?;
        let Some(row) = row.filter(|row| row.deleted_at.is_some()) else {
            return Ok(());
        };
        match moves::close(&mut db, &row).await {
            Ok(()) => return db.commit().await,
            Err(Error::NeedsMove(ids)) if first => {
                drop(db);
                let time = moves::FOR_THE_WORKER;
                moves::copy_all(database, Some(storage), project, &ids, time).await?;
            }
            Err(error) => return Err(error),
        }
    }
    Err(Error::Unavailable)
}

/// Removes a file for good, with everything that belongs to it. The caller holds the row.
pub async fn erase_row(db: &mut ProjectDb, row: &Row) -> Result<(), Error> {
    let mut files = vec![row.stored.clone()];
    for version in versions::of(db, row.id).await? {
        versions::delete(db, version.id).await?;
        files.push(version.stored);
    }
    for upload in store::meant_for(db, row.id).await? {
        store::delete(db, upload.id).await?;
        files.push(upload.stored);
    }
    store::delete(db, row.id).await?;
    erase(db, &files).await
}

/// Runs 30 days after a file went to the trash. Does nothing if it was restored.
pub async fn erase_ended(database: &PgPool, project: ProjectId, id: MediaId) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let now = OffsetDateTime::now_utc();
    let row = store::hold(&mut db, id).await?;
    let Some(row) = row.filter(|row| row.erase_at.is_some_and(|at| at <= now)) else {
        return Ok(());
    };
    erase_row(&mut db, &row).await?;
    let client = Client::on_the_server();
    let target = ("media", id.0);
    audit::record_in(&mut db, &client, Action::MediaErased, None, target).await?;
    db.commit().await
}

pub async fn erase_version(
    database: &PgPool,
    project: ProjectId,
    id: FileVersionId,
) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    if let Some(stored) = versions::take_ended(&mut db, id).await? {
        erase(&mut db, &[stored]).await?;
    }
    db.commit().await
}

/// Tells the worker to remove these files from the storage.
pub async fn erase(db: &mut ProjectDb, files: &[Stored]) -> Result<(), Error> {
    for bucket in [Bucket::Private, Bucket::Public] {
        let inside = files.iter().filter(|stored| stored.bucket() == bucket);
        let keys = inside.flat_map(Stored::files).map(|(key, _)| key).collect();
        erase_keys(db, bucket, keys).await?;
    }
    Ok(())
}

pub async fn erase_keys(
    db: &mut ProjectDb,
    bucket: Bucket,
    keys: Vec<String>,
) -> Result<(), Error> {
    for files in keys.chunks(FILES_PER_JOB) {
        let task = Task::EraseFiles {
            project: db.project,
            files: files.to_vec(),
            private: bucket == Bucket::Private,
        };
        outbox::add_task(db, task, None).await?;
    }
    Ok(())
}

pub async fn erase_files(storage: &Storage, files: &[String], private: bool) -> Result<(), Error> {
    let bucket = if private {
        Bucket::Private
    } else {
        Bucket::Public
    };
    for file in files {
        storage.delete(bucket, file).await?;
    }
    Ok(())
}

/// The service that looks into videos has this long for one file.
pub const PROBE_PATIENCE: Wait = Wait::from_secs(3 * 60);
