use sqlx::PgPool;

use super::{
    check::{self, Outcome},
    dto::MediaState,
    store::{self, Row},
};
use crate::{
    error::Error,
    modules::projects::{
        access::ProjectDb,
        ids::{MediaId, ProjectId},
    },
    storage::Storage,
    workers::outbox::{self, Task},
};

/// So that one job stays small.
const FILES_PER_JOB: usize = 500;

/// Run by the worker after an upload.
pub async fn check(
    database: &PgPool,
    storage: &Storage,
    project: ProjectId,
    id: MediaId,
) -> Result<(), Error> {
    let row = {
        let mut db = ProjectDb::open(database, project).await?;
        store::read(&mut db, id).await?
    };
    let Some(row) = row.filter(|row| row.state == MediaState::Checking) else {
        return Ok(());
    };
    let outcome = check::look(storage, &row).await?;
    let mut db = ProjectDb::open(database, project).await?;
    match outcome {
        Outcome::Refused(problem) => store::refuse(&mut db, id, problem).await?,
        Outcome::Accepted(found) => {
            if !store::accept(&mut db, id, &found).await? {
                // Deleted while the worker looked. The new files must go too.
                let row = Row {
                    extension: Some(found.extension.to_owned()),
                    sizes: found.sizes,
                    ..row
                };
                erase(&mut db, &[row]).await?;
            }
        }
    }
    db.commit().await
}

/// A day after the start of an upload: the place it was sent to is emptied, and an upload that led to nothing is forgotten.
pub async fn tidy(
    database: &PgPool,
    storage: &Storage,
    project: ProjectId,
    id: MediaId,
) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let row = store::hold(&mut db, id).await?;
    if row.is_some_and(|row| row.state != MediaState::Ready) {
        store::delete(&mut db, id).await?;
    }
    db.commit().await?;
    let key = format!("{}/{}", project.0, id.0);
    Ok(storage.delete(&storage.settings.uploads, &key).await?)
}

/// Tells the worker to remove the files of these rows from the storage.
pub async fn erase(db: &mut ProjectDb, rows: &[Row]) -> Result<(), Error> {
    let files: Vec<String> = rows.iter().flat_map(Row::files).collect();
    for files in files.chunks(FILES_PER_JOB) {
        let task = Task::EraseFiles {
            project: db.project,
            files: files.to_vec(),
        };
        outbox::add_task(db, task, None).await?;
    }
    Ok(())
}

pub async fn erase_files(storage: &Storage, files: &[String]) -> Result<(), Error> {
    for file in files {
        storage.delete(&storage.settings.media, file).await?;
    }
    Ok(())
}
