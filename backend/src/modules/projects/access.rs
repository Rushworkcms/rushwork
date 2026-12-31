//! The only way into a project. A handler that does not ask for `ProjectAccess` has no project to work with,
//! and every query on project rows needs a `ProjectDb`, so forgetting the project does not compile.

use std::{collections::BTreeSet, ops::Deref, ops::DerefMut};

use axum::{
    extract::{FromRequestParts, RawPathParams},
    http::request::Parts,
};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool, Postgres, Transaction};
use utoipa::ToSchema;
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
        auth::{domain::ids::UserId, handlers::Current, infrastructure::accounts},
        websites::dto::EnvironmentKind,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
#[schema(as = ProjectState)]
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
    /// Where an app may publish. `None` for people, whose role decides.
    publishes_to: Option<BTreeSet<EnvironmentKind>>,
    /// Whether the list of members already has today as their last day here.
    seen_today: bool,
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
        Self::of(app, client, person, project).await
    }

    /// For something that we signed for this project. Whether the person still belongs to it is asked anew.
    pub async fn again(
        app: &App,
        client: Client,
        person: Current,
        project: ProjectId,
    ) -> Result<Self, Error> {
        let mut db = ProjectDb::open(&app.database, project).await?;
        let project = store::read(&mut db).await?;
        db.commit().await?;
        Self::of(app, client, person, project).await
    }

    async fn of(
        app: &App,
        client: Client,
        person: Current,
        project: Option<store::Project>,
    ) -> Result<Self, Error> {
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
            publishes_to: None,
            seen_today: membership.seen_today,
        })
    }

    /// An app, with the permissions it was given. It has no role.
    pub(crate) fn program(
        app: &App,
        client: Client,
        project: store::Project,
        id: Uuid,
        permissions: BTreeSet<Permission>,
        publishes_to: BTreeSet<EnvironmentKind>,
    ) -> Self {
        Self {
            app: app.clone(),
            client,
            person: Current::program(id),
            project,
            role: RoleId(Uuid::nil()),
            owner: false,
            permissions,
            publishes_to: Some(publishes_to),
            seen_today: true,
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

    /// A program outside, which gets no private values.
    pub fn is_app(&self) -> bool {
        self.publishes_to.is_some()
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

    /// For changing something. The project cannot be archived, suspended or deleted until this transaction ends.
    pub async fn db_to_change(&self) -> Result<ProjectDb, Error> {
        let mut db = self.db().await?;
        still_open(store::hold(&mut db).await?)?;
        Ok(db)
    }

    /// For a change that first counts what is there. Only one at a time goes through, so two cannot both take the last place.
    /// The strong lock comes first: two requests that go from the weak one to this one would block each other.
    pub async fn db_to_count(&self) -> Result<ProjectDb, Error> {
        let mut db = self.db().await?;
        still_open(store::hold_alone(&mut db).await?)?;
        Ok(db)
    }

    /// For looking at something.
    pub async fn may(&self, permission: Permission) -> Result<(), Error> {
        if self.has(permission) {
            return Ok(());
        }
        self.refuse(permission).await
    }

    async fn refuse(&self, permission: Permission) -> Result<(), Error> {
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

    /// Asked before a change starts. `db_to_change` asks for the state again, because it can be another one by then.
    pub async fn may_change(&self, permission: Permission) -> Result<(), Error> {
        self.may(permission).await?;
        self.not_archived()
    }

    /// Publishing, taking offline and planning. Production asks for a right of its own on top of the first one,
    /// and an app publishes only to the environments on its list.
    pub async fn may_publish(&self, kind: EnvironmentKind) -> Result<(), Error> {
        self.may_change(Permission::ContentPublish).await?;
        let fine = match &self.publishes_to {
            Some(list) => list.contains(&kind),
            None => {
                kind != EnvironmentKind::Production
                    || self.has(Permission::ContentPublishProduction)
            }
        };
        if fine {
            return Ok(());
        }
        self.refuse(Permission::ContentPublishProduction).await
    }

    /// Changing what websites get in development. The right to publish types counts only on top of the first one.
    pub async fn may_publish_types(&self) -> Result<(), Error> {
        self.may_change(Permission::TypesManage).await?;
        self.may(Permission::TypesPublish).await
    }

    /// Moving types asks for the right to publish them. Entries, and everything that goes to production,
    /// ask for the right to publish there.
    pub async fn may_release(
        &self,
        kind: EnvironmentKind,
        types: bool,
        entries: bool,
    ) -> Result<(), Error> {
        if types {
            self.may_publish_types().await?;
        }
        if entries || !types || kind == EnvironmentKind::Production {
            return self.may_publish(kind).await;
        }
        match &self.publishes_to {
            Some(list) if !list.contains(&kind) => self.refuse(Permission::ContentPublish).await,
            _ => Ok(()),
        }
    }

    /// Creating, replacing and revoking keys. Those of production ask for a right of their own on top of the first one.
    pub async fn may_manage_keys(&self, kind: EnvironmentKind) -> Result<(), Error> {
        self.may_change(Permission::KeysManage).await?;
        if kind == EnvironmentKind::Production {
            self.may(Permission::KeysManageProduction).await?;
        }
        Ok(())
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

/// Nothing changes in a project that is archived, suspended or gone.
pub fn still_open(project: Option<store::Project>) -> Result<(), Error> {
    match project.ok_or(Error::NotFound)?.state() {
        State::Active => Ok(()),
        State::Archived => Err(Error::ProjectArchived),
        State::Suspended => Err(Error::ProjectSuspended),
    }
}

/// For work that somebody planned: whether that person or app could still publish there now.
pub async fn still_may_publish(
    db: &mut ProjectDb,
    who: UserId,
    kind: EnvironmentKind,
) -> Result<bool, Error> {
    let Some(membership) = store::membership(db, who).await? else {
        return apps::store::may_publish(db, who, kind).await;
    };
    if !accounts::is_open(&mut **db, who).await? {
        return Ok(false);
    }
    let permissions = known(&membership.permissions);
    let in_production = permissions.contains(&Permission::ContentPublishProduction);
    Ok(membership.owner
        || (permissions.contains(&Permission::ContentPublish)
            && (kind != EnvironmentKind::Production || in_production)))
}

fn publishes_types(permissions: &BTreeSet<Permission>) -> bool {
    permissions.contains(&Permission::TypesManage)
        && permissions.contains(&Permission::TypesPublish)
}

/// The same as `may_publish_types`, asked anew inside the transaction (ASVS 8.3.2).
pub async fn still_may_publish_types(db: &mut ProjectDb, who: UserId) -> Result<bool, Error> {
    let Some(membership) = store::membership(db, who).await? else {
        return Ok(publishes_types(&apps::store::permissions(db, who).await?));
    };
    let allowed = membership.owner || publishes_types(&known(&membership.permissions));
    Ok(allowed && accounts::is_open(&mut **db, who).await?)
}

/// The same as `may_release`, for the moment when the release runs.
pub async fn still_may_release(
    db: &mut ProjectDb,
    who: UserId,
    kind: EnvironmentKind,
    types: bool,
    entries: bool,
) -> Result<bool, Error> {
    let publishing = entries || !types || kind == EnvironmentKind::Production;
    if publishing && !still_may_publish(db, who, kind).await? {
        return Ok(false);
    }
    if !types {
        return Ok(true);
    }
    if store::membership(db, who).await?.is_none()
        && !apps::store::environments(db, who.0).await?.contains(&kind)
    {
        return Ok(false);
    }
    still_may_publish_types(db, who).await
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
        let access = Member::from_request_parts(parts, app).await?.enter()?;
        if !access.seen_today {
            let mut db = access.db().await?;
            store::see(&mut db, access.user()).await?;
            db.commit().await?;
        }
        Ok(access)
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
        if accounts::runs_the_server(&app.database, person.user).await? {
            Ok(Self(person))
        } else {
            Err(Error::NotFound)
        }
    }
}
