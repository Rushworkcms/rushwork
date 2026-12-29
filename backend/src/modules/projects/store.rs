use sqlx::PgPool;
use time::OffsetDateTime;

use super::{
    access::{ProjectDb, State},
    dto::{DeletedProject, KeysOverview, PeopleOverview, WebsitesOverview},
    ids::{ProjectId, RoleId},
};
use crate::{error::Error, modules::auth::domain::ids::UserId};

#[derive(Clone, sqlx::FromRow)]
pub struct Project {
    pub id: ProjectId,
    pub slug: String,
    pub name: String,
    pub created_at: OffsetDateTime,
    pub archived_at: Option<OffsetDateTime>,
    pub suspended_at: Option<OffsetDateTime>,
    pub erase_at: Option<OffsetDateTime>,
}

impl Project {
    pub const fn state(&self) -> State {
        match (self.suspended_at, self.archived_at) {
            (Some(_), _) => State::Suspended,
            (None, Some(_)) => State::Archived,
            (None, None) => State::Active,
        }
    }

    pub const fn state_name(&self) -> &'static str {
        match self.state() {
            State::Active => "active",
            State::Archived => "archived",
            State::Suspended => "suspended",
        }
    }

    pub fn state_since(&self) -> OffsetDateTime {
        self.suspended_at
            .or(self.archived_at)
            .unwrap_or(self.created_at)
    }
}

/// Without a membership check. Only the door and the server owner's page use it.
pub async fn find(database: &PgPool, slug: &str, deleted: bool) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, created_at, archived_at, suspended_at, erase_at from projects
         where slug = $1 and (deleted_at is not null) = $2 and (erase_at is null or erase_at > now())",
    );
    Ok(project
        .bind(slug)
        .bind(deleted)
        .fetch_optional(database)
        .await?)
}

pub async fn read(db: &mut ProjectDb) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, created_at, archived_at, suspended_at, erase_at from projects
         where id = $1 and deleted_at is null",
    );
    Ok(project.bind(db.project).fetch_optional(&mut **db).await?)
}

/// Also a deleted one, for the letter that says so.
pub async fn read_any(db: &mut ProjectDb) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, created_at, archived_at, suspended_at, erase_at from projects where id = $1",
    );
    Ok(project.bind(db.project).fetch_optional(&mut **db).await?)
}

#[derive(sqlx::FromRow)]
pub struct Membership {
    pub role_id: RoleId,
    pub role: String,
    pub owner: bool,
    pub permissions: Vec<String>,
    pub joined_at: OffsetDateTime,
}

pub async fn membership(db: &mut ProjectDb, user: UserId) -> Result<Option<Membership>, Error> {
    let membership = sqlx::query_as(
        "select m.role_id, r.name as role, r.owner, m.joined_at,
                array(select p.permission from role_permissions p where p.project_id = m.project_id and p.role_id = m.role_id) as permissions
         from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id
         where m.project_id = $1 and m.user_id = $2",
    );
    Ok(membership
        .bind(db.project)
        .bind(user)
        .fetch_optional(&mut **db)
        .await?)
}

/// The projects a person belongs to, deleted ones left out.
pub async fn memberships(database: &PgPool, user: UserId) -> Result<Vec<ProjectId>, Error> {
    let mut db = as_person(database, user).await?;
    let projects = sqlx::query_scalar(
        "select m.project_id from project_members m join projects p on p.id = m.project_id
         where m.user_id = $1 and p.deleted_at is null",
    );
    Ok(projects.bind(user).fetch_all(&mut *db).await?)
}

/// Shows the memberships of one person, before any project is known.
async fn as_person(
    database: &PgPool,
    user: UserId,
) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, Error> {
    let mut db = database.begin().await?;
    sqlx::query("select set_config('rushwork.person', $1, true)")
        .bind(user.0.to_string())
        .execute(&mut *db)
        .await?;
    Ok(db)
}

/// By name. `after` is the page address of the last project you have.
pub async fn mine(
    database: &PgPool,
    user: UserId,
    after: Option<&str>,
    most: i64,
) -> Result<Vec<Project>, Error> {
    let mut db = as_person(database, user).await?;
    let projects = sqlx::query_as(
        "select p.id, p.slug, p.name, p.created_at, p.archived_at, p.suspended_at, p.erase_at
         from project_members m join projects p on p.id = m.project_id
         where m.user_id = $1 and p.deleted_at is null
           and ($2::text is null or (p.name, p.id) > (select a.name, a.id from projects a join project_members n on n.project_id = a.id
                                                      where a.slug = $2 and n.user_id = $1))
         order by p.name, p.id limit $3",
    );
    Ok(projects
        .bind(user)
        .bind(after)
        .bind(most)
        .fetch_all(&mut *db)
        .await?)
}

pub async fn members(db: &mut ProjectDb) -> Result<i64, Error> {
    let count = sqlx::query_scalar("select count(*) from project_members where project_id = $1");
    Ok(count.bind(db.project).fetch_one(&mut **db).await?)
}

/// Deleted projects that can still be restored. The caller keeps only those the person owns.
pub async fn deleted(
    database: &PgPool,
    user: UserId,
) -> Result<Vec<(ProjectId, DeletedProject)>, Error> {
    #[derive(sqlx::FromRow)]
    struct Row {
        id: ProjectId,
        #[sqlx(flatten)]
        project: DeletedProject,
    }
    let mut db = as_person(database, user).await?;
    let rows: Vec<Row> = sqlx::query_as(
        "select p.id, p.slug, p.name, p.erase_at, u.name as deleted_by
         from project_members m join projects p on p.id = m.project_id left join users u on u.id = p.deleted_by
         where m.user_id = $1 and p.deleted_at is not null and p.erase_at > now() order by p.erase_at desc limit 50",
    )
    .bind(user)
    .fetch_all(&mut *db)
    .await?;
    Ok(rows.into_iter().map(|row| (row.id, row.project)).collect())
}

/// Returns false when the page address is taken, which the random part makes rare.
pub async fn create(db: &mut ProjectDb, slug: &str, name: &str) -> Result<bool, Error> {
    let created = sqlx::query(
        "insert into projects (id, slug, name) values ($1, $2, $3) on conflict (slug) do nothing",
    )
    .bind(db.project)
    .bind(slug)
    .bind(name)
    .execute(&mut **db)
    .await?;
    Ok(created.rows_affected() == 1)
}

pub async fn rename(db: &mut ProjectDb, name: &str) -> Result<(), Error> {
    sqlx::query("update projects set name = $2 where id = $1")
        .bind(db.project)
        .bind(name)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Each of these returns false when the project was in that state already.
pub async fn archive(db: &mut ProjectDb, by: UserId) -> Result<bool, Error> {
    let done = sqlx::query("update projects set archived_at = now(), archived_by = $2 where id = $1 and archived_at is null and deleted_at is null")
        .bind(db.project)
        .bind(by)
        .execute(&mut **db)
        .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn reopen(db: &mut ProjectDb) -> Result<bool, Error> {
    let done = sqlx::query("update projects set archived_at = null, archived_by = null where id = $1 and archived_at is not null and deleted_at is null")
        .bind(db.project)
        .execute(&mut **db)
        .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn suspend(db: &mut ProjectDb, suspended: bool) -> Result<bool, Error> {
    let done = sqlx::query(
        "update projects set suspended_at = case when $2 then now() end
         where id = $1 and (suspended_at is not null) <> $2 and deleted_at is null",
    )
    .bind(db.project)
    .bind(suspended)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Returns the moment it is erased.
pub async fn delete(db: &mut ProjectDb, by: UserId) -> Result<Option<OffsetDateTime>, Error> {
    let erase_at = sqlx::query_scalar(
        "update projects set deleted_at = now(), deleted_by = $2, erase_at = now() + interval '30 days'
         where id = $1 and deleted_at is null returning erase_at",
    );
    Ok(erase_at
        .bind(db.project)
        .bind(by)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn restore(db: &mut ProjectDb) -> Result<bool, Error> {
    let done = sqlx::query(
        "update projects set deleted_at = null, deleted_by = null, erase_at = null
         where id = $1 and deleted_at is not null and erase_at > now()",
    )
    .bind(db.project)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// Everything in it goes with it, because each project table points here. Returns false when it was restored meanwhile.
pub async fn erase(db: &mut ProjectDb) -> Result<bool, Error> {
    let erased = sqlx::query("delete from projects where id = $1 and erase_at <= now()")
        .bind(db.project)
        .execute(&mut **db)
        .await?;
    Ok(erased.rows_affected() == 1)
}

pub async fn owners(db: &mut ProjectDb) -> Result<Vec<(UserId, String)>, Error> {
    let owners = sqlx::query_as(
        "select u.id, u.name from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id
         join users u on u.id = m.user_id where m.project_id = $1 and r.owner order by m.joined_at, u.id",
    );
    Ok(owners.bind(db.project).fetch_all(&mut **db).await?)
}

/// For the server owner's page. By name.
pub async fn all(database: &PgPool, after: Option<&str>, most: i64) -> Result<Vec<Project>, Error> {
    let projects = sqlx::query_as(
        "select id, slug, name, created_at, archived_at, suspended_at, erase_at from projects
         where deleted_at is null and ($1::text is null or (name, id) > (select a.name, a.id from projects a where a.slug = $1))
         order by name, id limit $2",
    );
    Ok(projects.bind(after).bind(most).fetch_all(database).await?)
}

pub async fn environments(db: &mut ProjectDb) -> Result<i64, Error> {
    let count = sqlx::query_scalar(
        "select count(*) from environments where project_id = $1 and archived_at is null",
    );
    Ok(count.bind(db.project).fetch_one(&mut **db).await?)
}

pub async fn people(db: &mut ProjectDb) -> Result<PeopleOverview, Error> {
    let people = sqlx::query_as(
        "select (select count(*) from project_members where project_id = $1) as members,
                (select count(*) from project_members where project_id = $1 and not two_step_on(user_id)) as without_two_step,
                (select count(*) from invitations where project_id = $1 and expires_at > now()) as waiting_invitations",
    );
    Ok(people.bind(db.project).fetch_one(&mut **db).await?)
}

pub async fn websites(db: &mut ProjectDb) -> Result<WebsitesOverview, Error> {
    let (total, verified) = sqlx::query_as(
        "select count(*), count(*) filter (where state = 'verified') from websites where project_id = $1",
    )
    .bind(db.project)
    .fetch_one(&mut **db)
    .await?;
    let missing = sqlx::query_as(
        "select id, host, missing_since + interval '7 days' as ends_at from websites
         where project_id = $1 and state = 'verified' and missing_since is not null order by missing_since limit 10",
    )
    .bind(db.project)
    .fetch_all(&mut **db)
    .await?;
    Ok(WebsitesOverview {
        total,
        verified,
        missing,
    })
}

pub async fn keys(db: &mut ProjectDb) -> Result<KeysOverview, Error> {
    let (total, last_used_at) = sqlx::query_as(
        "select count(*) filter (where revoked_at is null and (ends_at is null or ends_at > now())), max(last_used_at)
         from api_keys where project_id = $1",
    )
    .bind(db.project)
    .fetch_one(&mut **db)
    .await?;
    let ending = sqlx::query_as(
        "select id, name, ends_at from api_keys
         where project_id = $1 and revoked_at is null and ends_at between now() and now() + interval '14 days'
         order by ends_at limit 10",
    )
    .bind(db.project)
    .fetch_all(&mut **db)
    .await?;
    Ok(KeysOverview {
        total,
        last_used_at,
        ending,
    })
}
