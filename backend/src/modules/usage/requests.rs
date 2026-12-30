//! Counts what websites ask for. The numbers wait in memory, so a read stays a read, and a crash loses at most 30 seconds of them.

use std::{
    collections::HashMap,
    sync::{Mutex, PoisonError},
    time::Duration,
};

use sqlx::PgPool;
use time::{Date, OffsetDateTime};

use super::store;
use crate::{
    App,
    error::Error,
    middleware::limiter::MINUTE,
    modules::projects::{access::ProjectDb, ids::ProjectId},
};

const SAVE_EVERY: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Default)]
struct Counted {
    requests: u32,
    busiest_minute: u32,
}

#[derive(Default)]
pub struct Counter(Mutex<HashMap<(ProjectId, Date), Counted>>);

impl Counter {
    fn add(&self, key: (ProjectId, Date), more: Counted) {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let sum = waiting.entry(key).or_default();
        sum.requests = sum.requests.saturating_add(more.requests);
        sum.busiest_minute = sum.busiest_minute.max(more.busiest_minute);
    }

    /// What cannot be saved now waits for the next time.
    pub async fn save(&self, database: &PgPool) -> Result<(), Error> {
        let waiting = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        let mut result = Ok(());
        for (key, counted) in waiting {
            if result.is_ok() {
                result = save(database, key, counted).await;
                if result.is_ok() {
                    continue;
                }
            }
            self.add(key, counted);
        }
        result
    }

    /// Until the server has answered its last request, and once more then.
    pub async fn save_until(&self, database: &PgPool, end: impl Future<Output = ()>) {
        let mut end = std::pin::pin!(end);
        loop {
            let over = tokio::select! {
                () = &mut end => true,
                () = tokio::time::sleep(SAVE_EVERY) => false,
            };
            if self.save(database).await.is_err() {
                tracing::warn!("The number of requests could not be saved");
            }
            if over {
                break;
            }
        }
    }
}

async fn save(
    database: &PgPool,
    (project, day): (ProjectId, Date),
    counted: Counted,
) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let busiest = i32::try_from(counted.busiest_minute).unwrap_or(i32::MAX);
    store::add(&mut db, day, counted.requests.into(), busiest).await?;
    db.commit().await
}

impl App {
    /// The limit for everything that websites read of one project, whatever they read it with.
    /// `own` is the limit that was chosen for this project.
    pub async fn count_request(&self, project: ProjectId, own: Option<i32>) -> Result<(), Error> {
        let most = own.unwrap_or(self.settings.limits.per_minute);
        let most = u32::try_from(most).map_err(|_| Error::Internal)?;
        // The highest number that a window reaches is its busiest minute, for all servers together.
        let place = self
            .within("project-use", &project.0.to_string(), most, MINUTE)
            .await
            .map_err(Error::TooMany)?;
        let one = Counted {
            requests: 1,
            busiest_minute: place,
        };
        let day = OffsetDateTime::now_utc().date();
        self.requests.add((project, day), one);
        Ok(())
    }
}
