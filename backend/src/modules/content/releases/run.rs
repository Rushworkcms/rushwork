//! The worker's part of a release.

use std::{collections::BTreeSet, sync::Arc};

use sqlx::PgPool;

use super::{
    check::{self, Checked},
    dto::{ReleaseProblem, ReleaseState, Work},
    sides, store,
};
use crate::{
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        auth::domain::ids::UserId,
        content::{
            changes, drafts, entries,
            jobs::{self, store::NewJob},
            publishing::{self, Publication, Wanted},
            types, values,
        },
        media::moves,
        projects::{
            self,
            access::{ProjectDb, still_may_release, still_open},
            ids::{EntryId, ProjectId, ReleaseId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
    storage::Storage,
};

/// After this many tries it says that it failed, and somebody can start it again. That is about 8 minutes.
const MOST_TRIES: i32 = 5;

/// All of it or nothing. Running it again changes nothing, because it is over then.
pub async fn run(
    database: &PgPool,
    storage: Option<&Arc<Storage>>,
    project: ProjectId,
    id: ReleaseId,
    tries: i32,
) -> Result<(), Error> {
    let patience = moves::FOR_A_RELEASE;
    let done = moves::with_copies(database, storage, project, patience, || {
        attempt(database, project, id)
    });
    let problems = match done.await {
        Ok(problems) => problems,
        Err(error @ (Error::Internal | Error::Unavailable | Error::NeedsMove(_)))
            if tries < MOST_TRIES =>
        {
            return Err(error);
        }
        Err(error) => vec![ReleaseProblem {
            problem: error.parts().1.to_owned(),
            ..ReleaseProblem::default()
        }],
    };
    if problems.is_empty() {
        return Ok(());
    }
    // Whatever was done halfway went away with its transaction.
    let mut db = ProjectDb::open(database, project).await?;
    if store::end(&mut db, id, ReleaseState::Failed, &problems).await? {
        record(&mut db, Action::ReleaseFailed, id).await?;
    }
    db.commit().await
}

async fn record(db: &mut ProjectDb, action: Action, id: ReleaseId) -> Result<(), Error> {
    audit::record_in(db, &Client::at_its_time(), action, None, ("release", id.0)).await
}

/// Returns what stands in the way. Nothing is changed then.
async fn attempt(
    database: &PgPool,
    project: ProjectId,
    id: ReleaseId,
) -> Result<Vec<ReleaseProblem>, Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let Some(release) = store::started(&mut db, id).await? else {
        return Ok(Vec::new());
    };
    // Held in the order of every other change. Then it is read again, because another worker can have done it meanwhile.
    let held = projects::store::hold(&mut db).await?;
    store::hold_environment(&mut db, release.to_id).await?;
    let Some(release) = store::started(&mut db, id).await? else {
        return Ok(Vec::new());
    };
    if release.state.is_over() {
        return Ok(Vec::new());
    }
    still_open(held)?;
    let by = release.started_by.ok_or(Error::PermissionDenied)?;
    let (with_types, with_entries) = (release.types > 0, release.entries > 0);
    if !still_may_release(&mut db, by, release.to_kind, with_types, with_entries).await? {
        return Err(Error::PermissionDenied);
    }
    let (from, to) = sides(&mut db, release.from_kind, release.to_kind).await?;
    let work = Work {
        from,
        to,
        types: store::types(&mut db, id).await?,
        entries: store::items(&mut db, id).await?,
    };
    let entries: BTreeSet<_> = work.entries.iter().map(|one| one.entry).collect();
    if i32::try_from(entries.len()) != Ok(release.entries) {
        // Erased for good since then. Nobody can say which one, and leaving it out would not be what was agreed to.
        return Ok(vec![ReleaseProblem {
            problem: "gone".to_owned(),
            ..ReleaseProblem::default()
        }]);
    }
    let checked = check::check(&mut db, &work, async |done| {
        // In a transaction of its own, so that others can see how far it is.
        let mut db = ProjectDb::open(database, project).await?;
        store::progress(&mut db, id, done).await?;
        db.commit().await
    })
    .await?;
    if !checked.problems.is_empty() {
        return Ok(checked.problems);
    }
    write(&mut db, id, by, &work, &checked).await?;
    store::end(&mut db, id, ReleaseState::Finished, &[]).await?;
    record(&mut db, Action::ReleaseFinished, id).await?;
    db.commit().await?;
    Ok(Vec::new())
}

/// The check has locked every entry, and the environment is held.
async fn write(
    db: &mut ProjectDb,
    id: ReleaseId,
    by: UserId,
    work: &Work,
    checked: &Checked,
) -> Result<(), Error> {
    // All files at once, so the copies are made in one go.
    moves::open(db, &checked.files).await?;
    if !work.types.is_empty() && work.to.kind != EnvironmentKind::Development {
        let before = types::schema_in(db, work.to.id, work.to.kind).await?;
        types::release(db, work.to.id, id, by, checked.types.released()).await?;
        for new in &work.types {
            // The release may move only the type, and leave entries there that hold a value from before.
            let old = before.by_id(new.id);
            let private = old.map(|old| changes::newly_private(new, old));
            let private = private.unwrap_or_default();
            if let Some(work) = drafts::take_out(db, work.to.id, new, &private).await? {
                let new = NewJob {
                    of: new.id,
                    version: new.version,
                    work,
                    by,
                };
                jobs::store::add(db, new).await?;
            }
            let place = (work.to.id, work.to.kind);
            let released = checked.types.released().by_id(new.id);
            let released = released.ok_or(Error::Internal)?;
            values::settle(db, place, old, (released, new.version), by).await?;
        }
    }
    // They are sorted, so two releases take them in the same order.
    for (of, language, slug) in &checked.addresses {
        entries::hold_slug(db, TypeId(*of), language, slug).await?;
    }
    let before = store::free_addresses(db, work.to.id, &work.entries).await?;
    let moving = work.entries.iter();
    let moving = moving.map(|one| (EntryId(one.entry), one.language.as_str()));
    values::free_copies(db, work.to.id, &moving.collect::<Vec<_>>()).await?;
    let views = values::views(db, work.to.id, work.to.kind).await?;
    let languages = types::languages(db).await?;
    let main = languages.into_iter().find(|language| language.main);
    let main = main.ok_or(Error::Internal)?.code;
    for chunk in work.entries.chunks(check::CHUNK) {
        let mut documents = store::documents(db, chunk).await?;
        for one in chunk {
            let place = (one.entry, one.language.clone());
            let document = documents.remove(&place).ok_or(Error::Internal)?;
            let of = TypeId(one.type_id);
            let is_main = one.language == main;
            let ready = publishing::fit(&checked.types, of, one.number, document, is_main)?;
            let new = Publication {
                environment: work.to.id,
                kind: work.to.kind,
                entry: EntryId(one.entry),
                language: &one.language,
                wanted: Wanted::Exactly(one.number),
                user: by,
            };
            let of = checked.types.newest.by_id(of).ok_or(Error::Internal)?;
            let before = before.get(&place).map(String::as_str);
            publishing::write(db, of, &new, &ready, (before, &views)).await?;
        }
    }
    Ok(())
}
