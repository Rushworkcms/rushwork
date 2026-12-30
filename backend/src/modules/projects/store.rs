use std::collections::BTreeSet;

use sqlx::PgPool;
use time::OffsetDateTime;

use super::{
    access::{ProjectDb, State, known},
    dto::{
        ContentOverview, DeletedProject, KeysOverview, MainWebsite, PeopleOverview,
        WebsitesOverview,
    },
    ids::{ProjectId, RoleId},
    permission::Permission,
};
use crate::{
    error::Error,
    modules::{auth::domain::ids::UserId, websites::dto::EnvironmentKind},
};

#[derive(Clone, sqlx::FromRow)]
pub struct Project {
    pub id: ProjectId,
    pub slug: String,
    pub name: String,
    pub description: String,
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

    pub fn state_since(&self) -> OffsetDateTime {
        self.suspended_at
            .or(self.archived_at)
            .unwrap_or(self.created_at)
    }
}

/// Without a membership check. Only the door and the server owner's page use it.
pub async fn find(database: &PgPool, slug: &str, deleted: bool) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, description, created_at, archived_at, suspended_at, erase_at from projects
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
        "select id, slug, name, description, created_at, archived_at, suspended_at, erase_at from projects
         where id = $1 and deleted_at is null",
    );
    Ok(project.bind(db.project).fetch_optional(&mut **db).await?)
}

/// Like `read`. Nobody archives, suspends, renames or deletes it until the transaction ends.
/// Always the first row that a change holds, so two changes cannot wait for each other.
pub async fn hold(db: &mut ProjectDb) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, description, created_at, archived_at, suspended_at, erase_at from projects
         where id = $1 and deleted_at is null for share",
    );
    Ok(project.bind(db.project).fetch_optional(&mut **db).await?)
}

/// Like `hold`, and every other change waits too.
pub async fn hold_alone(db: &mut ProjectDb) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, description, created_at, archived_at, suspended_at, erase_at from projects
         where id = $1 and deleted_at is null for no key update",
    );
    Ok(project.bind(db.project).fetch_optional(&mut **db).await?)
}

/// Whether it still sends letters about what happens in it, and is visited.
pub async fn sends_letters(db: &mut ProjectDb) -> Result<bool, Error> {
    let project = read(db).await?;
    Ok(project.is_some_and(|project| project.suspended_at.is_none()))
}

/// Also a deleted one, for the letter that says so.
pub async fn read_any(db: &mut ProjectDb) -> Result<Option<Project>, Error> {
    let project = sqlx::query_as(
        "select id, slug, name, description, created_at, archived_at, suspended_at, erase_at from projects where id = $1",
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
    pub seen_today: bool,
}

pub async fn membership(db: &mut ProjectDb, user: UserId) -> Result<Option<Membership>, Error> {
    let membership = sqlx::query_as(
        "select m.role_id, r.name as role, r.owner, m.joined_at,
                m.seen_on is not distinct from (now() at time zone 'utc')::date as seen_today,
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

/// Their last day in this project is today.
pub async fn see(db: &mut ProjectDb, user: UserId) -> Result<(), Error> {
    sqlx::query(
        "update project_members set seen_on = (now() at time zone 'utc')::date
         where project_id = $1 and user_id = $2 and seen_on is distinct from (now() at time zone 'utc')::date",
    )
    .bind(db.project)
    .bind(user)
    .execute(&mut **db)
    .await?;
    Ok(())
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

#[derive(sqlx::FromRow)]
pub struct Mine {
    #[sqlx(flatten)]
    pub project: Project,
    pub role: String,
    pub owner: bool,
    pub joined_at: OffsetDateTime,
    pub active_at: OffsetDateTime,
    pub members: i64,
    /// Only for people whose role may see websites. The caller asks for that.
    pub website: Option<String>,
    pub environment: Option<EnvironmentKind>,
    words: Option<Vec<String>>,
}

impl Mine {
    pub fn permissions(&self) -> BTreeSet<Permission> {
        if self.owner {
            return Permission::ALL.iter().copied().collect();
        }
        known(self.words.as_deref().unwrap_or_default())
    }
}

/// The last project of the page before. Its own values, so the next page is right even when that project is gone by then.
pub struct Place<T> {
    pub slug: String,
    pub value: T,
}

pub enum Order {
    Name(Option<Place<String>>),
    Created(Option<Place<OffsetDateTime>>),
    Active(Option<Place<OffsetDateTime>>),
}

/// Which of their own projects a person wants to see.
pub struct Wanted<'a> {
    pub user: UserId,
    pub search: Option<&'a str>,
    pub state: Option<State>,
    pub order: Order,
    pub most: i64,
}

macro_rules! mine {
    ($after:literal, $order:literal) => {
        concat!(
            "with mine as (
                 select p.id, p.slug, p.name, p.description, p.created_at, p.archived_at, p.suspended_at, p.erase_at,
                        m.role_id, r.name as role, r.owner, m.joined_at,
                        coalesce((select max(a.at) from audit_events a where a.project_id = p.id), p.created_at) as active_at
                 from project_members m join projects p on p.id = m.project_id join roles r on r.project_id = m.project_id and r.id = m.role_id
                 where m.user_id = $1 and p.deleted_at is null and ($2::text is null or strpos(lower(p.name), lower($2)) > 0)
                   and ($3::text is null or $3 = case when p.suspended_at is not null then 'suspended'
                                                      when p.archived_at is not null then 'archived' else 'active' end)
             ), page as (select * from mine where ",
            $after,
            " order by ",
            $order,
            " limit $4)
             select page.*, f.* from page cross join lateral project_facts(page.id, page.role_id) f order by ",
            $order
        )
    };
}

/// Row security shows one project at a time, so the facts of each are read only for this page.
pub async fn mine(database: &PgPool, wanted: Wanted<'_>) -> Result<Vec<Mine>, Error> {
    let mut db = as_person(database, wanted.user).await?;
    let (projects, slug, name, at) = match wanted.order {
        Order::Name(after) => {
            let (slug, name) = after.map(|place| (place.slug, place.value)).unzip();
            let sql = mine!(
                "($5::text is null or (name, slug) > ($6, $5)) and $7::timestamptz is null",
                "name, slug"
            );
            (sqlx::query_as(sql), slug, name, None)
        }
        Order::Created(after) => {
            let (slug, at) = after.map(|place| (place.slug, place.value)).unzip();
            let sql = mine!(
                "($5::text is null or (created_at, slug) < ($7, $5)) and $6::text is null",
                "created_at desc, slug desc"
            );
            (sqlx::query_as(sql), slug, None, at)
        }
        Order::Active(after) => {
            let (slug, at) = after.map(|place| (place.slug, place.value)).unzip();
            let sql = mine!(
                "($5::text is null or (active_at, slug) < ($7, $5)) and $6::text is null",
                "active_at desc, slug desc"
            );
            (sqlx::query_as(sql), slug, None, at)
        }
    };
    Ok(projects
        .bind(wanted.user)
        .bind(wanted.search)
        .bind(wanted.state)
        .bind(wanted.most)
        .bind(slug)
        .bind(name)
        .bind(at)
        .fetch_all(&mut *db)
        .await?)
}

/// By name, and only those whose name contains the text.
pub async fn names(
    database: &PgPool,
    user: UserId,
    search: Option<&str>,
    most: i64,
) -> Result<Vec<Project>, Error> {
    let mut db = as_person(database, user).await?;
    let projects = sqlx::query_as(
        "select p.id, p.slug, p.name, p.description, p.created_at, p.archived_at, p.suspended_at, p.erase_at
         from project_members m join projects p on p.id = m.project_id
         where m.user_id = $1 and p.deleted_at is null and ($2::text is null or strpos(lower(p.name), lower($2)) > 0)
         order by p.name, p.id limit $3",
    );
    Ok(projects
        .bind(user)
        .bind(search)
        .bind(most)
        .fetch_all(&mut *db)
        .await?)
}

pub async fn members(db: &mut ProjectDb) -> Result<i64, Error> {
    let count = sqlx::query_scalar("select count(*) from project_members where project_id = $1");
    Ok(count.bind(db.project).fetch_one(&mut **db).await?)
}

/// Deleted projects that this person owns and can still restore.
pub async fn deleted(database: &PgPool, user: UserId) -> Result<Vec<DeletedProject>, Error> {
    let mut db = as_person(database, user).await?;
    let projects = sqlx::query_as(
        "select p.slug, p.name, p.erase_at, u.name as deleted_by
         from project_members m join projects p on p.id = m.project_id join roles r on r.project_id = m.project_id and r.id = m.role_id
         left join users u on u.id = p.deleted_by
         where m.user_id = $1 and r.owner and p.deleted_at is not null and p.erase_at > now() order by p.erase_at desc limit 50",
    );
    Ok(projects.bind(user).fetch_all(&mut *db).await?)
}

/// Returns false when the page address is taken, which the random part makes rare.
pub async fn create(
    db: &mut ProjectDb,
    slug: &str,
    name: &str,
    description: &str,
) -> Result<bool, Error> {
    let created = sqlx::query(
        "insert into projects (id, slug, name, description) values ($1, $2, $3, $4) on conflict (slug) do nothing",
    )
    .bind(db.project)
    .bind(slug)
    .bind(name)
    .bind(description)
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

pub async fn describe(db: &mut ProjectDb, description: &str) -> Result<(), Error> {
    sqlx::query("update projects set description = $2 where id = $1")
        .bind(db.project)
        .bind(description)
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
    let due = "select true from projects where id = $1 and erase_at <= now() for update";
    let due: Option<bool> = sqlx::query_scalar(due)
        .bind(db.project)
        .fetch_optional(&mut **db)
        .await?;
    if due.is_none() {
        return Ok(false);
    }
    // First, because a language cannot go while a text in it is still there.
    for sql in [
        "delete from entries where project_id = $1",
        "delete from projects where id = $1",
    ] {
        sqlx::query(sql).bind(db.project).execute(&mut **db).await?;
    }
    Ok(true)
}

pub async fn owners(db: &mut ProjectDb) -> Result<Vec<(UserId, String)>, Error> {
    let owners = sqlx::query_as(
        "select u.id, u.name from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id
         join users u on u.id = m.user_id where m.project_id = $1 and r.owner order by m.joined_at, u.id",
    );
    Ok(owners.bind(db.project).fetch_all(&mut **db).await?)
}

/// For the server owner's page. By name.
pub async fn all(
    database: &PgPool,
    after: Option<Place<String>>,
    most: i64,
) -> Result<Vec<Project>, Error> {
    let (slug, name) = after.map(|place| (place.slug, place.value)).unzip();
    let projects = sqlx::query_as(
        "select id, slug, name, description, created_at, archived_at, suspended_at, erase_at from projects
         where deleted_at is null and ($1::text is null or (name, slug) > ($2, $1)) order by name, slug limit $3",
    );
    Ok(projects
        .bind(slug)
        .bind(name)
        .bind(most)
        .fetch_all(database)
        .await?)
}

/// Those that are open, the highest first.
pub async fn environments(db: &mut ProjectDb) -> Result<Vec<EnvironmentKind>, Error> {
    let kinds = sqlx::query_scalar(
        "select kind from environments where project_id = $1 and archived_at is null
         order by array_position(array['production', 'staging', 'development'], kind)",
    );
    Ok(kinds.bind(db.project).fetch_all(&mut **db).await?)
}

pub async fn content(db: &mut ProjectDb) -> Result<ContentOverview, Error> {
    let published_at = sqlx::query_scalar(
        "select max(d.published_at) from published_documents d
         join environments e on e.project_id = d.project_id and e.id = d.environment_id
         where d.project_id = $1 and e.kind = 'production'",
    );
    Ok(ContentOverview {
        published_at: published_at.bind(db.project).fetch_one(&mut **db).await?,
    })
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
    // In the same order as `project_facts`.
    let main: Option<MainWebsite> = sqlx::query_as(
        "select w.id, w.host from websites w join environments e on e.project_id = w.project_id and e.id = w.environment_id
         where w.project_id = $1
         order by w.main desc, e.kind = 'production' desc, w.state = 'verified' desc, w.created_at, w.id limit 1",
    )
    .bind(db.project)
    .fetch_optional(&mut **db)
    .await?;
    Ok(WebsitesOverview {
        main,
        total,
        verified,
        missing,
    })
}

pub async fn keys(db: &mut ProjectDb) -> Result<KeysOverview, Error> {
    let (total, for_production, last_used_at) = sqlx::query_as(
        "select count(*) filter (where revoked_at is null and (ends_at is null or ends_at > now())),
                count(*) filter (where revoked_at is null and (ends_at is null or ends_at > now()) and e.kind = 'production'),
                max(last_used_at)
         from api_keys k join environments e on e.project_id = k.project_id and e.id = k.environment_id where k.project_id = $1",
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
        for_production,
        last_used_at,
        ending,
    })
}
