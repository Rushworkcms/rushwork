//! The only way into a project. A handler that does not ask for `ProjectAccess` has no project to work with,
//! and every query on project rows needs a `ProjectDb`, so forgetting the project does not compile.

use std::{collections::BTreeSet, ops::Deref, ops::DerefMut};

use axum::{
    extract::{FromRequestParts, RawPathParams},
    http::request::Parts,
};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use uuid::Uuid;

use super::{
    ids::{ProjectId, RoleId},
    permission::Permission,
    store,
};
use crate::{
    App,
    error::Error,
    middleware::{client::Client, csrf, limiter::MINUTE},
    modules::{
        apps,
        audit::{self, Action},
        auth::{domain::ids::UserId, handlers::Current},
    },
};

/// A transaction that shows and accepts rows of one project only. PostgreSQL enforces it.
/// The setting ends with the transaction, so the next request on this connection starts without it.
pub struct ProjectDb {
    transaction: Transaction<'static, Postgres>,
    pub project: ProjectId,
}

impl ProjectDb {
    /// For the door in this file, and for the worker, which acts for nobody.
    pub(crate) async fn open(database: &PgPool, project: ProjectId) -> Result<Self, Error> {
        let mut transaction = database.begin().await?;
        sqlx::query("select set_config('rushwork.project', $1, true)")
            .bind(project.0.to_string())
            .execute(&mut *transaction)
            .await?;
        Ok(Self {
            transaction,
            project,
        })
    }

    pub async fn commit(self) -> Result<(), Error> {
        Ok(self.transaction.commit().await?)
    }
}

impl Deref for ProjectDb {
    type Target = PgConnection;

    fn deref(&self) -> &PgConnection {
        &self.transaction
    }
}

impl DerefMut for ProjectDb {
    fn deref_mut(&mut self) -> &mut PgConnection {
        &mut self.transaction
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Active,
    Archived,
    Suspended,
}

/// Somebody who belongs to a project, in whatever state it is. Only for leaving and for the owner's own buttons.
pub struct Member {
    app: App,
    pub client: Client,
    pub person: Current,
    pub project: store::Project,
    pub role: RoleId,
    pub owner: bool,
    permissions: BTreeSet<Permission>,
}

/// Somebody who may work in a project that is open.
pub struct ProjectAccess(pub Member);

impl Deref for ProjectAccess {
    type Target = Member;

    fn deref(&self) -> &Member {
        &self.0
    }
}

pub(crate) fn slug(params: &RawPathParams) -> Result<String, Error> {
    params
        .iter()
        .find(|(name, _)| *name == "project")
        .map(|(_, value)| value.to_owned())
        .ok_or(Error::Internal)
}

impl Member {
    /// Unknown, deleted and foreign projects give the same answer after the same work.
    pub async fn find(
        app: &App,
        client: Client,
        person: Current,
        slug: &str,
        deleted: bool,
    ) -> Result<Self, Error> {
        let project = store::find(&app.database, slug, deleted).await?;
        let id = project
            .as_ref()
            .map_or(ProjectId(Uuid::nil()), |project| project.id);
        let mut db = ProjectDb::open(&app.database, id).await?;
        let membership = store::membership(&mut db, person.user).await?;
        db.commit().await?;
        let (Some(project), Some(membership)) = (project, membership) else {
            return Err(Error::NotFound);
        };
        let permissions = if membership.owner {
            Permission::ALL.iter().copied().collect()
        } else {
            known(&membership.permissions)
        };
        Ok(Self {
            app: app.clone(),
            client,
            person,
            project,
            role: membership.role_id,
            owner: membership.owner,
            permissions,
        })
    }

    /// An app, with the permissions it was given. It has no role.
    pub(crate) fn program(
        app: &App,
        client: Client,
        project: store::Project,
        id: Uuid,
        permissions: BTreeSet<Permission>,
    ) -> Self {
        Self {
            app: app.clone(),
            client,
            person: Current::program(id),
            project,
            role: RoleId(Uuid::nil()),
            owner: false,
            permissions,
        }
    }

    /// Goes on into the project, if it is open and the role's two-step codes are on.
    pub fn enter(self) -> Result<ProjectAccess, Error> {
        if self.project.state() == State::Suspended {
            return Err(Error::ProjectSuspended);
        }
        if self.needs_two_step() && !self.person.two_step {
            return Err(Error::TwoStepRequired);
        }
        Ok(ProjectAccess(self))
    }

    pub fn user(&self) -> UserId {
        self.person.user
    }

    pub fn permissions(&self) -> &BTreeSet<Permission> {
        &self.permissions
    }

    pub fn has(&self, permission: Permission) -> bool {
        self.permissions.contains(&permission)
    }

    pub fn has_all(&self, wanted: &BTreeSet<Permission>) -> bool {
        self.permissions.is_superset(wanted)
    }

    pub fn needs_two_step(&self) -> bool {
        needs_two_step(self.owner, &self.permissions)
    }

    pub async fn db(&self) -> Result<ProjectDb, Error> {
        ProjectDb::open(&self.app.database, self.project.id).await
    }

    /// For looking at something.
    pub async fn may(&self, permission: Permission) -> Result<(), Error> {
        if self.has(permission) {
            return Ok(());
        }
        let who = format!(
            "{}:{}:{}",
            self.project.id.0,
            self.user().0,
            permission.name()
        );
        // Once a minute is enough to see that somebody tries.
        if self.app.within("denied", &who, 1, MINUTE).await.is_ok() {
            let mut db = self.db().await?;
            self.record(&mut db, Action::AccessDenied, ("user", self.user().0))
                .await?;
            db.commit().await?;
        }
        Err(Error::PermissionDenied)
    }

    /// For changing something. Nothing changes in an archived project.
    pub async fn may_change(&self, permission: Permission) -> Result<(), Error> {
        self.may(permission).await?;
        self.not_archived()
    }

    pub fn not_archived(&self) -> Result<(), Error> {
        match self.project.state() {
            State::Archived => Err(Error::ProjectArchived),
            _ => Ok(()),
        }
    }

    /// Archiving, deleting and ownership belong to the owners. No permission gives it to anybody else.
    pub fn is_owner(&self) -> Result<(), Error> {
        self.owner.then_some(()).ok_or(Error::PermissionDenied)
    }

    pub async fn record(
        &self,
        db: &mut ProjectDb,
        action: Action,
        target: (&'static str, Uuid),
    ) -> Result<(), Error> {
        audit::record_in(db, &self.client, action, Some(self.user()), target).await
    }
}

pub fn needs_two_step(owner: bool, permissions: &BTreeSet<Permission>) -> bool {
    owner
        || permissions
            .iter()
            .any(|permission| permission.needs_two_step())
}

pub fn known(words: &[String]) -> BTreeSet<Permission> {
    words
        .iter()
        .filter_map(|word| Permission::parse(word))
        .collect()
}

/// For work that somebody planned: whether that person or app could still do it now.
pub async fn still_may(
    db: &mut ProjectDb,
    who: UserId,
    permission: Permission,
) -> Result<bool, Error> {
    let permissions = match store::membership(db, who).await? {
        Some(membership) if membership.owner => return Ok(true),
        Some(membership) => membership.permissions,
        None => apps::store::permissions(db, who).await?.unwrap_or_default(),
    };
    Ok(known(&permissions).contains(&permission))
}

/// Whether a role in any project keeps this person from turning two-step codes off.
pub async fn role_needs_two_step(database: &PgPool, user: UserId) -> Result<bool, Error> {
    for project in store::memberships(database, user).await? {
        let mut db = ProjectDb::open(database, project).await?;
        let membership = store::membership(&mut db, user).await?;
        db.commit().await?;
        if membership.is_some_and(|found| needs_two_step(found.owner, &known(&found.permissions))) {
            return Ok(true);
        }
    }
    Ok(false)
}

impl FromRequestParts<App> for Member {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let person = Current::from_request_parts(parts, app).await?;
        let client = Client::from_request_parts(parts, app).await?;
        let params = RawPathParams::from_request_parts(parts, app)
            .await
            .map_err(|_| Error::NotFound)?;
        Self::find(app, client, person, &slug(&params)?, false).await
    }
}

impl FromRequestParts<App> for ProjectAccess {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        if let Some(token) = csrf::bearer(&parts.headers).map(str::to_owned) {
            return apps::door::open(parts, app, &token).await?.enter();
        }
        Member::from_request_parts(parts, app).await?.enter()
    }
}

/// The ID after the project in the address. One that is no ID belongs to nothing, so it is not found.
pub struct Id<T>(pub T);

impl<T: From<Uuid>> FromRequestParts<App> for Id<T> {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let params = RawPathParams::from_request_parts(parts, app)
            .await
            .map_err(|_| Error::NotFound)?;
        let (_, text) = params.iter().last().ok_or(Error::Internal)?;
        let id: Uuid = text.parse().map_err(|_| Error::NotFound)?;
        Ok(Self(id.into()))
    }
}

/// The person who runs this server. For everybody else these addresses do not exist.
pub struct ServerOwner(pub Current);

impl FromRequestParts<App> for ServerOwner {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let person = Current::from_request_parts(parts, app).await?;
        if crate::modules::auth::infrastructure::accounts::runs_the_server(
            &app.database,
            person.user,
        )
        .await?
        {
            Ok(Self(person))
        } else {
            Err(Error::NotFound)
        }
    }
}
