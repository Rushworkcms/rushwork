use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use super::store;
use crate::{
    error::Error,
    modules::projects::{
        access::ProjectDb,
        ids::{KeyId, ProjectId},
        service::tell_owners,
        store as projects,
    },
    workers::outbox::ProjectNews,
};

/// Tells the owners that a key ends soon, unless it was revoked, replaced or is gone, or the project is closed.
pub async fn warn(database: &PgPool, project: ProjectId, key: KeyId) -> Result<(), Error> {
    let mut db = ProjectDb::open(database, project).await?;
    if !projects::sends_letters(&mut db).await? {
        return Ok(());
    }
    let ends_at = store::read(&mut db, key).await?.and_then(|key| key.ends_at);
    let Some(ends_at) = ends_at else {
        return Ok(());
    };
    let news = if ends_at - OffsetDateTime::now_utc() <= Duration::days(1) {
        ProjectNews::KeyEndsTomorrow
    } else {
        ProjectNews::KeyEndsSoon
    };
    tell_owners(&mut db, news).await?;
    db.commit().await
}
