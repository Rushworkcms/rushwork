use std::time::Duration;

use axum::{Json, extract::State};
use serde::Serialize;
use tokio::time::timeout;
use utoipa::ToSchema;

use crate::{
    App,
    error::{Error, ErrorBody},
};

const PATIENCE: Duration = Duration::from_secs(2);

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Redis {
    Up,
    /// Everything still works. Address limits count per process and emails wait for the next check.
    Down,
    /// `REDIS_URL` is not set.
    Off,
}

#[derive(Serialize, ToSchema)]
pub struct Ready {
    redis: Redis,
}

/// The process answers. Restart it when this fails.
#[utoipa::path(get, path = "/health/live", tag = "Health", responses((status = 204, description = "Running")))]
pub async fn live() -> axum::http::StatusCode {
    axum::http::StatusCode::NO_CONTENT
}

/// The process can do its work. Send it no visitors when this fails.
#[utoipa::path(get, path = "/health/ready", tag = "Health", responses(
    (status = 200, description = "Ready", body = Ready),
    (status = 503, description = "PostgreSQL does not answer", body = ErrorBody)
))]
pub async fn ready(State(app): State<App>) -> Result<Json<Ready>, Error> {
    let database = async {
        timeout(PATIENCE, sqlx::query("select 1").execute(&app.database))
            .await
            .map_err(|_| Error::Unavailable)??;
        Ok::<_, Error>(())
    };
    let redis = async {
        let Some(mut connection) = app.redis.clone() else {
            return Redis::Off;
        };
        match timeout(PATIENCE, redis::cmd("PING").exec_async(&mut connection)).await {
            Ok(Ok(())) => Redis::Up,
            _ => Redis::Down,
        }
    };
    let (database, redis) = tokio::join!(database, redis);
    database?;
    Ok(Json(Ready { redis }))
}
