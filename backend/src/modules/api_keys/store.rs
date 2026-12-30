use ipnet::IpNet;
use time::OffsetDateTime;

use super::{
    dto::{self, Kind},
    networks,
    secret::{self, Key},
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EnvironmentId, KeyId},
        },
        websites::dto::EnvironmentKind,
    },
};

#[derive(sqlx::FromRow)]
pub struct Row {
    pub id: KeyId,
    pub name: String,
    pub kind: Kind,
    pub environment: EnvironmentKind,
    pub environment_id: EnvironmentId,
    finder: String,
    pub drafts: bool,
    pub per_minute: i32,
    pub networks: Vec<IpNet>,
    created_by: Option<String>,
    created_at: OffsetDateTime,
    last_used_at: Option<OffsetDateTime>,
    pub ends_at: Option<OffsetDateTime>,
}

impl From<Row> for dto::Key {
    fn from(row: Row) -> Self {
        Self {
            shown: secret::shown(row.kind, &row.finder),
            id: row.id,
            name: row.name,
            kind: row.kind,
            environment: row.environment,
            drafts: row.drafts,
            per_minute: row.per_minute,
            networks: row.networks.iter().map(networks::shown).collect(),
            created_by: row.created_by,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
            ends_at: row.ends_at,
        }
    }
}

/// Keys that work, newest first. Revoked and ended ones are gone for good.
pub async fn list(db: &mut ProjectDb) -> Result<Vec<Row>, Error> {
    let keys = sqlx::query_as(
        "select k.id, k.name, k.kind, e.kind as environment, k.environment_id, k.finder, k.drafts, k.per_minute, k.networks, u.name as created_by,
                k.created_at, k.last_used_at, k.ends_at
         from api_keys k join environments e on e.project_id = k.project_id and e.id = k.environment_id
         left join users u on u.id = k.created_by
         where k.project_id = $1 and k.revoked_at is null and (k.ends_at is null or k.ends_at > now())
         order by k.id desc limit 500",
    );
    Ok(keys.bind(db.project).fetch_all(&mut **db).await?)
}

/// Those that work.
pub async fn count(db: &mut ProjectDb) -> Result<i64, Error> {
    let count = sqlx::query_scalar(
        "select count(*) from api_keys where project_id = $1 and revoked_at is null and (ends_at is null or ends_at > now())",
    );
    Ok(count.bind(db.project).fetch_one(&mut **db).await?)
}

pub async fn read(db: &mut ProjectDb, id: KeyId) -> Result<Option<Row>, Error> {
    let key = sqlx::query_as(
        "select k.id, k.name, k.kind, e.kind as environment, k.environment_id, k.finder, k.drafts, k.per_minute, k.networks, u.name as created_by,
                k.created_at, k.last_used_at, k.ends_at
         from api_keys k join environments e on e.project_id = k.project_id and e.id = k.environment_id
         left join users u on u.id = k.created_by
         where k.project_id = $1 and k.id = $2 and k.revoked_at is null and (k.ends_at is null or k.ends_at > now())",
    );
    Ok(key
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

pub struct New<'a> {
    pub name: &'a str,
    pub key: &'a Key,
    pub environment: EnvironmentId,
    pub drafts: bool,
    pub per_minute: i32,
    pub networks: &'a [IpNet],
    pub by: UserId,
    pub days: Option<i32>,
    pub replaces: Option<KeyId>,
}

pub async fn add(db: &mut ProjectDb, new: New<'_>) -> Result<KeyId, Error> {
    let id = KeyId::new();
    sqlx::query(
        "insert into api_keys (project_id, id, environment_id, name, kind, finder, key_hash, drafts, created_by, ends_at, replaces, per_minute, networks)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, now() + $10 * interval '1 day', $11, $12, $13)",
    )
    .bind(db.project)
    .bind(id)
    .bind(new.environment)
    .bind(new.name)
    .bind(new.key.kind)
    .bind(&new.key.finder)
    .bind(new.key.hash().as_slice())
    .bind(new.drafts)
    .bind(new.by)
    .bind(new.days)
    .bind(new.replaces)
    .bind(new.per_minute)
    .bind(new.networks)
    .execute(&mut **db)
    .await?;
    Ok(id)
}

/// How long the key was made to work, so its replacement works as long. `None` for no end.
pub async fn days(db: &mut ProjectDb, id: KeyId) -> Result<Option<i32>, Error> {
    let days = sqlx::query_scalar(
        "select round(extract(epoch from ends_at - created_at) / 86400)::int from api_keys where project_id = $1 and id = $2",
    );
    Ok(days.bind(db.project).bind(id).fetch_one(&mut **db).await?)
}

/// Never makes a key work longer than it would have.
pub async fn end_in(db: &mut ProjectDb, id: KeyId, hours: i32) -> Result<(), Error> {
    sqlx::query(
        "update api_keys set ends_at = least(ends_at, now() + $3 * interval '1 hour') where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(hours)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// The caller read it in the same transaction, so it still works.
pub async fn change(
    db: &mut ProjectDb,
    id: KeyId,
    per_minute: i32,
    networks: &[IpNet],
) -> Result<(), Error> {
    sqlx::query(
        "update api_keys set per_minute = $3, networks = $4 where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(per_minute)
    .bind(networks)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Whether there ever was one, for telling an ended key from an unknown one.
pub async fn existed(db: &mut ProjectDb, id: KeyId) -> Result<bool, Error> {
    let found = sqlx::query_scalar(
        "select exists (select 1 from api_keys where project_id = $1 and id = $2)",
    );
    Ok(found.bind(db.project).bind(id).fetch_one(&mut **db).await?)
}

pub async fn revoke(db: &mut ProjectDb, id: KeyId) -> Result<bool, Error> {
    let revoked = sqlx::query(
        "update api_keys set revoked_at = now() where project_id = $1 and id = $2 and revoked_at is null",
    )
    .bind(db.project)
    .bind(id)
    .execute(&mut **db)
    .await?;
    Ok(revoked.rows_affected() == 1)
}
