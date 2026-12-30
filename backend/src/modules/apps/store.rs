use std::collections::BTreeSet;

use sqlx::PgPool;
use time::OffsetDateTime;
use uuid::Uuid;

use super::dto::Program;
use crate::{
    error::Error,
    modules::{
        api_keys::secret::Code,
        auth::domain::ids::UserId,
        projects::{
            access::{ProjectDb, known},
            ids::{AppId, ProjectId},
            permission::Permission,
        },
        websites::dto::EnvironmentKind,
    },
};

pub const START: &str = "rw_app_";
pub const MOST: i64 = 50;

#[derive(sqlx::FromRow)]
struct Row {
    id: AppId,
    name: String,
    description: String,
    permissions: Vec<String>,
    environments: Vec<EnvironmentKind>,
    finder: String,
    created_by: Option<String>,
    created_at: OffsetDateTime,
    last_used_at: Option<OffsetDateTime>,
}

impl From<Row> for Program {
    fn from(row: Row) -> Self {
        Self {
            id: row.id,
            name: row.name,
            description: row.description,
            permissions: known(&row.permissions),
            environments: row.environments.into_iter().collect(),
            token_start: format!("{START}{}...", row.finder),
            created_by: row.created_by,
            created_at: row.created_at,
            last_used_at: row.last_used_at,
        }
    }
}

pub async fn list(db: &mut ProjectDb, id: Option<AppId>) -> Result<Vec<Program>, Error> {
    let rows: Vec<Row> = sqlx::query_as(
        "select a.id, a.name, a.description, a.permissions, array(
                    select e.kind from app_environments x join environments e on e.project_id = x.project_id and e.id = x.environment_id
                    where x.project_id = a.project_id and x.app_id = a.id) as environments, a.finder, u.name as created_by, a.created_at, a.last_used_at
         from apps a left join users u on u.id = a.created_by
         where a.project_id = $1 and a.removed_at is null and ($2::uuid is null or a.id = $2) order by lower(a.name), a.id",
    )
    .bind(db.project)
    .bind(id)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().map(Into::into).collect())
}

pub struct Values<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub permissions: Vec<&'static str>,
}

/// `None` when the project has the most it can have.
pub async fn add(
    db: &mut ProjectDb,
    values: Values<'_>,
    token: &Code,
    by: UserId,
) -> Result<Option<AppId>, Error> {
    let id = AppId::new();
    let made = sqlx::query(
        "insert into apps (project_id, id, name, description, permissions, finder, token_hash, created_by)
         select $1, $2, $3, $4, $5, $6, $7, $8
         where (select count(*) from apps where project_id = $1 and removed_at is null) < $9",
    )
    .bind(db.project)
    .bind(id)
    .bind(values.name)
    .bind(values.description)
    .bind(values.permissions)
    .bind(&token.finder)
    .bind(token.hash())
    .bind(by)
    .bind(MOST)
    .execute(&mut **db)
    .await?;
    Ok((made.rows_affected() == 1).then_some(id))
}

pub async fn change(db: &mut ProjectDb, id: AppId, values: Values<'_>) -> Result<(), Error> {
    sqlx::query(
        "update apps set name = $3, description = $4, permissions = $5 where project_id = $1 and id = $2 and removed_at is null",
    )
    .bind(db.project)
    .bind(id)
    .bind(values.name)
    .bind(values.description)
    .bind(values.permissions)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// The old token stops with the next request.
pub async fn renew(db: &mut ProjectDb, id: AppId, token: &Code, by: UserId) -> Result<(), Error> {
    sqlx::query(
        "update apps set finder = $3, token_hash = $4, created_by = $5 where project_id = $1 and id = $2 and removed_at is null",
    )
    .bind(db.project)
    .bind(id)
    .bind(&token.finder)
    .bind(token.hash())
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Returns false when it is gone already. The name stays for the history of what it did.
pub async fn remove(db: &mut ProjectDb, id: AppId) -> Result<bool, Error> {
    let gone = sqlx::query(
        "update apps set removed_at = now(), permissions = '{}' where project_id = $1 and id = $2 and removed_at is null",
    );
    let gone = gone.bind(db.project).bind(id).execute(&mut **db).await?;
    Ok(gone.rows_affected() == 1)
}

/// Takes the place of the list before. Returns false when the project has no environment of one of these kinds.
pub async fn set_environments(
    db: &mut ProjectDb,
    id: AppId,
    kinds: &BTreeSet<EnvironmentKind>,
) -> Result<bool, Error> {
    sqlx::query("delete from app_environments where project_id = $1 and app_id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    let kinds: Vec<_> = kinds.iter().copied().collect();
    let set = sqlx::query(
        "insert into app_environments (project_id, app_id, environment_id)
         select project_id, $2, id from environments where project_id = $1 and kind = any ($3)",
    )
    .bind(db.project)
    .bind(id)
    .bind(&kinds)
    .execute(&mut **db)
    .await?;
    Ok(set.rows_affected() == kinds.len() as u64)
}

/// Where an app may publish.
pub async fn environments(
    db: &mut ProjectDb,
    id: Uuid,
) -> Result<BTreeSet<EnvironmentKind>, Error> {
    let kinds: Vec<EnvironmentKind> = sqlx::query_scalar(
        "select e.kind from app_environments x join environments e on e.project_id = x.project_id and e.id = x.environment_id
         where x.project_id = $1 and x.app_id = $2",
    )
    .bind(db.project)
    .bind(id)
    .fetch_all(&mut **db)
    .await?;
    Ok(kinds.into_iter().collect())
}

/// Empty when no app of this project has this ID.
async fn permissions(db: &mut ProjectDb, id: UserId) -> Result<BTreeSet<Permission>, Error> {
    let permissions: Option<Vec<String>> = sqlx::query_scalar(
        "select permissions from apps where project_id = $1 and id = $2 and removed_at is null",
    )
    .bind(db.project)
    .bind(id)
    .fetch_optional(&mut **db)
    .await?;
    Ok(known(&permissions.unwrap_or_default()))
}

/// For work that an app planned. False when no app of this project has this ID.
pub async fn may_publish(
    db: &mut ProjectDb,
    id: UserId,
    kind: EnvironmentKind,
) -> Result<bool, Error> {
    let permissions = permissions(db, id).await?;
    Ok(permissions.contains(&Permission::ContentPublish)
        && environments(db, id.0).await?.contains(&kind))
}

/// For a release that an app started.
pub async fn may_release_types(
    db: &mut ProjectDb,
    id: UserId,
    kind: EnvironmentKind,
) -> Result<bool, Error> {
    let permissions = permissions(db, id).await?;
    Ok(permissions.contains(&Permission::TypesManage)
        && environments(db, id.0).await?.contains(&kind))
}

#[derive(sqlx::FromRow)]
pub struct Found {
    pub id: Uuid,
    pub project_id: ProjectId,
    pub token_hash: Vec<u8>,
    pub permissions: Vec<String>,
    /// An hour has passed since the last use that was noted.
    pub touch: bool,
}

/// Row security shows only the row with this finder.
pub async fn find(database: &PgPool, finder: &str) -> Result<Option<Found>, Error> {
    let mut db = database.begin().await?;
    sqlx::query("select set_config('rushwork.finder', $1, true)")
        .bind(finder)
        .execute(&mut *db)
        .await?;
    let found = sqlx::query_as(
        "select id, project_id, token_hash, permissions, coalesce(last_used_at < now() - interval '1 hour', true) as touch
         from apps where finder = $1 and removed_at is null",
    );
    Ok(found.bind(finder).fetch_optional(&mut *db).await?)
}

pub async fn touch(db: &mut ProjectDb, id: Uuid) -> Result<(), Error> {
    sqlx::query("update apps set last_used_at = now() where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}
