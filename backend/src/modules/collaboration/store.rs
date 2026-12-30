use std::collections::BTreeSet;

use sqlx::PgPool;

use super::dto::{Invitation, MemberRow};
use crate::{
    error::Error,
    modules::{
        auth::domain::{fields::Email, ids::UserId, token::Token},
        projects::{
            access::{ProjectDb, known},
            ids::{InvitationId, ProjectId, RoleId},
            permission::{Permission, STARTING_ROLES},
        },
    },
};

/// Returns the owner role.
pub async fn add_starting_roles(db: &mut ProjectDb) -> Result<RoleId, Error> {
    let mut owner = None;
    for role in STARTING_ROLES {
        let id = RoleId::new();
        sqlx::query(
            "insert into roles (project_id, id, name, description, owner) values ($1, $2, $3, $4, $5)",
        )
        .bind(db.project)
        .bind(id)
        .bind(role.name)
        .bind(role.description)
        .bind(role.owner)
        .execute(&mut **db)
        .await?;
        give_permissions(db, id, role.permissions.iter().copied()).await?;
        if role.owner {
            owner = Some(id);
        }
    }
    owner.ok_or(Error::Internal)
}

async fn give_permissions(
    db: &mut ProjectDb,
    role: RoleId,
    permissions: impl Iterator<Item = Permission>,
) -> Result<(), Error> {
    let words: Vec<_> = permissions
        .map(|permission| permission.name().to_owned())
        .collect();
    sqlx::query(
        "insert into role_permissions (project_id, role_id, permission) select $1, $2, word from unnest($3) as word",
    )
    .bind(db.project)
    .bind(role)
    .bind(words)
    .execute(&mut **db)
    .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct RoleRow {
    pub id: RoleId,
    pub name: String,
    pub description: String,
    pub owner: bool,
    pub members: i64,
    words: Vec<String>,
}

impl RoleRow {
    pub fn permissions(&self) -> BTreeSet<Permission> {
        if self.owner {
            Permission::ALL.iter().copied().collect()
        } else {
            known(&self.words)
        }
    }
}

/// The owner role first, then in the order they were made.
pub async fn roles(db: &mut ProjectDb) -> Result<Vec<RoleRow>, Error> {
    let roles = sqlx::query_as(
        "select r.id, r.name, r.description, r.owner,
                (select count(*) from project_members m where m.project_id = r.project_id and m.role_id = r.id) as members,
                array(select p.permission from role_permissions p where p.project_id = r.project_id and p.role_id = r.id) as words
         from roles r where r.project_id = $1 order by r.owner desc, r.id",
    );
    Ok(roles.bind(db.project).fetch_all(&mut **db).await?)
}

/// Locked until the transaction ends, so its permissions cannot change between the check and the use.
pub async fn role(db: &mut ProjectDb, id: RoleId) -> Result<Option<RoleRow>, Error> {
    let role = sqlx::query_as(
        "select r.id, r.name, r.description, r.owner,
                (select count(*) from project_members m where m.project_id = r.project_id and m.role_id = r.id) as members,
                array(select p.permission from role_permissions p where p.project_id = r.project_id and p.role_id = r.id) as words
         from roles r where r.project_id = $1 and r.id = $2 for update of r",
    );
    Ok(role
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn role_name_is_taken(
    db: &mut ProjectDb,
    name: &str,
    except: Option<RoleId>,
) -> Result<bool, Error> {
    let taken = sqlx::query_scalar(
        "select exists (select 1 from roles where project_id = $1 and lower(name) = lower($2) and id is distinct from $3)",
    );
    Ok(taken
        .bind(db.project)
        .bind(name)
        .bind(except)
        .fetch_one(&mut **db)
        .await?)
}

pub const MOST_ROLES: i64 = 50;

pub async fn count_roles(db: &mut ProjectDb) -> Result<i64, Error> {
    let count = sqlx::query_scalar("select count(*) from roles where project_id = $1");
    Ok(count.bind(db.project).fetch_one(&mut **db).await?)
}

pub async fn add_role(
    db: &mut ProjectDb,
    name: &str,
    description: &str,
    permissions: &BTreeSet<Permission>,
) -> Result<RoleId, Error> {
    let id = RoleId::new();
    sqlx::query("insert into roles (project_id, id, name, description) values ($1, $2, $3, $4)")
        .bind(db.project)
        .bind(id)
        .bind(name)
        .bind(description)
        .execute(&mut **db)
        .await?;
    give_permissions(db, id, permissions.iter().copied()).await?;
    Ok(id)
}

pub async fn change_role(
    db: &mut ProjectDb,
    id: RoleId,
    name: &str,
    description: &str,
    permissions: &BTreeSet<Permission>,
) -> Result<(), Error> {
    sqlx::query("update roles set name = $3, description = $4 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(name)
        .bind(description)
        .execute(&mut **db)
        .await?;
    sqlx::query("delete from role_permissions where project_id = $1 and role_id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    give_permissions(db, id, permissions.iter().copied()).await
}

/// Waiting invitations for this role go with it.
pub async fn delete_role(db: &mut ProjectDb, id: RoleId) -> Result<(), Error> {
    sqlx::query("delete from roles where project_id = $1 and id = $2 and not owner")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

pub async fn add_member(db: &mut ProjectDb, user: UserId, role: RoleId) -> Result<bool, Error> {
    let added = sqlx::query(
        "insert into project_members (project_id, user_id, role_id) values ($1, $2, $3) on conflict do nothing",
    )
    .bind(db.project)
    .bind(user)
    .bind(role)
    .execute(&mut **db)
    .await?;
    Ok(added.rows_affected() == 1)
}

/// In the order they joined.
pub async fn members(
    db: &mut ProjectDb,
    after: Option<UserId>,
    most: i64,
) -> Result<Vec<MemberRow>, Error> {
    let members = sqlx::query_as(
        "select u.id, u.name, u.email, m.role_id, r.name as role, r.owner, two_step_on(u.id) as two_step, m.joined_at, m.seen_on::text
         from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id join users u on u.id = m.user_id
         where m.project_id = $1
           and ($2::uuid is null or (m.joined_at, m.user_id) > (select a.joined_at, a.user_id from project_members a
                                                               where a.project_id = $1 and a.user_id = $2))
         order by m.joined_at, m.user_id limit $3",
    );
    Ok(members
        .bind(db.project)
        .bind(after)
        .bind(most)
        .fetch_all(&mut **db)
        .await?)
}

pub async fn member(db: &mut ProjectDb, user: UserId) -> Result<Option<MemberRow>, Error> {
    let member = sqlx::query_as(
        "select u.id, u.name, u.email, m.role_id, r.name as role, r.owner, two_step_on(u.id) as two_step, m.joined_at, m.seen_on::text
         from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id join users u on u.id = m.user_id
         where m.project_id = $1 and m.user_id = $2",
    );
    Ok(member
        .bind(db.project)
        .bind(user)
        .fetch_optional(&mut **db)
        .await?)
}

/// Locks every owner first, so two owners who leave at the same moment cannot both find the other one still there.
pub async fn is_only_owner(db: &mut ProjectDb, user: UserId) -> Result<bool, Error> {
    let owners: Vec<UserId> = sqlx::query_scalar(
        "select m.user_id from project_members m join roles r on r.project_id = m.project_id and r.id = m.role_id
         where m.project_id = $1 and r.owner order by m.user_id for update of m",
    )
    .bind(db.project)
    .fetch_all(&mut **db)
    .await?;
    Ok(owners == [user])
}

pub async fn give_role(db: &mut ProjectDb, user: UserId, role: RoleId) -> Result<(), Error> {
    sqlx::query("update project_members set role_id = $3 where project_id = $1 and user_id = $2")
        .bind(db.project)
        .bind(user)
        .bind(role)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Invitations that this person sent stop working too.
pub async fn remove_member(db: &mut ProjectDb, user: UserId) -> Result<bool, Error> {
    sqlx::query("delete from invitations where project_id = $1 and invited_by = $2")
        .bind(db.project)
        .bind(user)
        .execute(&mut **db)
        .await?;
    let removed = sqlx::query("delete from project_members where project_id = $1 and user_id = $2")
        .bind(db.project)
        .bind(user)
        .execute(&mut **db)
        .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn address_is_member(db: &mut ProjectDb, email: &Email) -> Result<bool, Error> {
    let member = sqlx::query_scalar(
        "select exists (select 1 from project_members m join users u on u.id = m.user_id
                        where m.project_id = $1 and u.email_normalized = $2)",
    );
    Ok(member
        .bind(db.project)
        .bind(&email.normalized)
        .fetch_one(&mut **db)
        .await?)
}

/// An older invitation for the same address stops working.
pub async fn invite(
    db: &mut ProjectDb,
    email: &Email,
    role: RoleId,
    sender: UserId,
) -> Result<InvitationId, Error> {
    sqlx::query("delete from invitations where project_id = $1 and email_normalized = $2")
        .bind(db.project)
        .bind(&email.normalized)
        .execute(&mut **db)
        .await?;
    let id = InvitationId::new();
    sqlx::query(
        "insert into invitations (project_id, id, email, email_normalized, role_id, invited_by) values ($1, $2, $3, $4, $5, $6)",
    )
    .bind(db.project)
    .bind(id)
    .bind(&email.shown)
    .bind(&email.normalized)
    .bind(role)
    .bind(sender)
    .execute(&mut **db)
    .await?;
    Ok(id)
}

pub async fn invitations(db: &mut ProjectDb) -> Result<Vec<Invitation>, Error> {
    let invitations = sqlx::query_as(
        "select i.id, i.email, r.name as role, u.name as invited_by, i.expires_at
         from invitations i join roles r on r.project_id = i.project_id and r.id = i.role_id join users u on u.id = i.invited_by
         where i.project_id = $1 and i.expires_at > now() order by i.id desc limit 500",
    );
    Ok(invitations.bind(db.project).fetch_all(&mut **db).await?)
}

pub async fn invitation(db: &mut ProjectDb, id: InvitationId) -> Result<Option<Invitation>, Error> {
    let invitation = sqlx::query_as(
        "select i.id, i.email, r.name as role, u.name as invited_by, i.expires_at
         from invitations i join roles r on r.project_id = i.project_id and r.id = i.role_id join users u on u.id = i.invited_by
         where i.project_id = $1 and i.id = $2 and i.expires_at > now()",
    );
    Ok(invitation
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Returns false when it is gone already, so two answers at the same moment cannot both win.
pub async fn delete_invitation(db: &mut ProjectDb, id: InvitationId) -> Result<bool, Error> {
    let deleted = sqlx::query("delete from invitations where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(deleted.rows_affected() == 1)
}

pub async fn cancel_invitations(db: &mut ProjectDb) -> Result<(), Error> {
    sqlx::query("delete from invitations where project_id = $1")
        .bind(db.project)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Gives the invitation its link, right before the email leaves.
pub async fn set_token(db: &mut ProjectDb, id: InvitationId, token: &Token) -> Result<(), Error> {
    sqlx::query("update invitations set token_hash = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(token.hash().as_slice())
        .execute(&mut **db)
        .await?;
    Ok(())
}

#[derive(sqlx::FromRow)]
pub struct Waiting {
    pub id: InvitationId,
    pub email: String,
    pub role_id: RoleId,
    pub sender: UserId,
    pub sender_name: String,
}

/// The project of a link. Row security shows this one row, because the token was sent with the question.
pub async fn project_of(database: &PgPool, token: &Token) -> Result<Option<ProjectId>, Error> {
    use std::fmt::Write;
    let mut hash = String::with_capacity(64);
    for byte in token.hash() {
        let _ = write!(hash, "{byte:02x}");
    }
    let mut db = database.begin().await?;
    sqlx::query("select set_config('rushwork.invitation', $1, true)")
        .bind(hash)
        .execute(&mut *db)
        .await?;
    let project = sqlx::query_scalar("select project_id from invitations where token_hash = $1");
    Ok(project
        .bind(token.hash().as_slice())
        .fetch_optional(&mut *db)
        .await?)
}

/// Locked, so one link is used once.
pub async fn waiting(db: &mut ProjectDb, token: &Token) -> Result<Option<Waiting>, Error> {
    let waiting = sqlx::query_as(
        "select i.id, i.email, i.role_id, i.invited_by as sender, u.name as sender_name
         from invitations i join users u on u.id = i.invited_by
         where i.project_id = $1 and i.token_hash = $2 and i.expires_at > now() and u.status = 'active' for update of i",
    );
    Ok(waiting
        .bind(db.project)
        .bind(token.hash().as_slice())
        .fetch_optional(&mut **db)
        .await?)
}
