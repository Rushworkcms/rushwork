use sqlx::PgPool;

use super::dto::{Count, Own, Requests, Storage, Usage};
use crate::{
    config::{GB, Limits},
    error::Error,
    modules::{api_keys, media, projects::access::ProjectDb, websites},
    workers::outbox,
};

#[derive(Default, sqlx::FromRow)]
struct Row {
    websites: Option<i32>,
    keys: Option<i32>,
    bytes: Option<i64>,
    per_minute: Option<i32>,
    jobs: Option<i32>,
}

async fn read(db: &mut ProjectDb) -> Result<Row, Error> {
    let row = sqlx::query_as(
        "select websites, keys, bytes, per_minute, jobs from project_limits where project_id = $1",
    );
    let row = row.bind(db.project).fetch_optional(&mut **db).await?;
    Ok(row.unwrap_or_default())
}

/// What counts for this project now.
pub async fn limits(db: &mut ProjectDb, server: &Limits) -> Result<Limits, Error> {
    let own = read(db).await?;
    Ok(Limits {
        websites: own.websites.unwrap_or(server.websites),
        keys: own.keys.unwrap_or(server.keys),
        bytes: own.bytes.or(server.bytes),
        per_minute: own.per_minute.unwrap_or(server.per_minute),
        jobs: own.jobs.unwrap_or(server.jobs),
    })
}

/// The only one that the delivery role can read.
pub async fn per_minute(db: &mut ProjectDb) -> Result<Option<i32>, Error> {
    let own = sqlx::query_scalar("select per_minute from project_limits where project_id = $1");
    let own: Option<Option<i32>> = own.bind(db.project).fetch_optional(&mut **db).await?;
    Ok(own.flatten())
}

pub async fn own(db: &mut ProjectDb) -> Result<Own, Error> {
    let own = read(db).await?;
    Ok(Own {
        websites: own.websites,
        keys: own.keys,
        storage_gb: own.bytes.and_then(|bytes| i32::try_from(bytes / GB).ok()),
        per_minute: own.per_minute,
        jobs: own.jobs,
    })
}

/// The caller holds the project alone, so nobody adds the row in between.
pub async fn change(db: &mut ProjectDb, own: &Own) -> Result<(), Error> {
    sqlx::query("insert into project_limits (project_id) values ($1) on conflict do nothing")
        .bind(db.project)
        .execute(&mut **db)
        .await?;
    sqlx::query(
        "update project_limits set websites = $2, keys = $3, bytes = $4, per_minute = $5, jobs = $6 where project_id = $1",
    )
    .bind(db.project)
    .bind(own.websites)
    .bind(own.keys)
    .bind(own.storage_gb.map(|gb| i64::from(gb) * GB))
    .bind(own.per_minute)
    .bind(own.jobs)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn usage(db: &mut ProjectDb, server: &Limits) -> Result<Usage, Error> {
    let most = limits(db, server).await?;
    let (busiest_minute, last_30_days) = sqlx::query_as(
        "select coalesce(max(busiest_minute), 0), coalesce(sum(requests), 0)::bigint from project_usage
         where project_id = $1 and day > (now() at time zone 'utc')::date - 30",
    )
    .bind(db.project)
    .fetch_one(&mut **db)
    .await?;
    Ok(Usage {
        websites: Count {
            used: websites::store::count(db).await?,
            most: most.websites,
        },
        keys: Count {
            used: api_keys::store::count(db).await?,
            most: most.keys,
        },
        storage: Storage {
            used: media::store::bytes(db).await?,
            most: most.bytes,
        },
        requests: Requests {
            busiest_minute,
            last_30_days,
            most: most.per_minute,
        },
        jobs: Count {
            used: outbox::running(db).await?,
            most: most.jobs,
        },
    })
}

/// Adds what one server counted. Another one may do the same at this moment.
/// An erased project has no row to add to, and that is fine.
pub async fn add(
    db: &mut ProjectDb,
    day: time::Date,
    requests: i64,
    busiest_minute: i32,
) -> Result<(), Error> {
    sqlx::query(
        "insert into project_usage (project_id, day) select id, $2 from projects where id = $1 on conflict do nothing",
    )
    .bind(db.project)
    .bind(day)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "update project_usage set requests = requests + $3, busiest_minute = greatest(busiest_minute, $4)
         where project_id = $1 and day = $2",
    )
    .bind(db.project)
    .bind(day)
    .bind(requests)
    .bind(busiest_minute)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Run by the worker, for every project.
pub async fn forget_old(database: &PgPool) -> Result<(), Error> {
    sqlx::query("select forget_old_usage()")
        .execute(database)
        .await?;
    Ok(())
}
