use std::collections::BTreeSet;

use axum::{
    Json,
    extract::{FromRequestParts, Query, State},
    http::{HeaderMap, StatusCode, request::Parts},
};

use super::{
    dto::{
        Accept, AfterMember, GiveRole, Invitation, InvitationDetails, Invitations, Invite, Joined,
        MemberRow, Members, Permissions, Role, Roles, SaveRole,
    },
    invitations,
    store::{self, RoleRow},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::{client::Client, limiter::HOUR},
    modules::{
        audit::Action,
        auth::{
            domain::{
                fields::{self, Email},
                ids::UserId,
            },
            dto::TokenOnly,
            handlers::{AnySession, Current, welcome_cookies},
        },
        projects::{
            access::{Id, Member, ProjectAccess, needs_two_step},
            ids::{InvitationId, RoleId},
            permission::Permission,
        },
    },
    workers::outbox::{self, Mail},
};

const PER_PAGE: usize = 100;

const LAST_OWNER: Error = Error::Conflict(
    "last_owner",
    "This is the only owner. Make someone else an owner first.",
);

/// Who is in the project, in the order they joined.
///
/// Needs `members.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/members", tag = "People", params(("project" = String, Path), AfterMember), responses(
    (status = 200, body = Members, description = "100 at a time"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn members(
    access: ProjectAccess,
    Query(page): Query<AfterMember>,
) -> Result<Json<Members>, Error> {
    access.may(Permission::MembersRead).await?;
    let mut db = access.db().await?;
    let most = i64::try_from(PER_PAGE + 1).map_err(|_| Error::Internal)?;
    let mut members = store::members(&mut db, page.after, most).await?;
    let more = members.len() > PER_PAGE;
    members.truncate(PER_PAGE);
    Ok(Json(Members { members, more }))
}

/// One member.
///
/// Needs `members.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/members/{user_id}", tag = "People", params(("project" = String, Path), ("user_id" = UserId, Path)), responses(
    (status = 200, body = MemberRow),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn member(access: ProjectAccess, Id(user): Id<UserId>) -> Result<Json<MemberRow>, Error> {
    access.may(Permission::MembersRead).await?;
    let mut db = access.db().await?;
    let member = store::member(&mut db, user).await?;
    Ok(Json(member.ok_or(Error::NotFound)?))
}

/// What one member may do.
///
/// Needs `members.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/members/{user_id}/permissions", tag = "People", params(("project" = String, Path), ("user_id" = UserId, Path)), responses(
    (status = 200, body = Permissions),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn member_permissions(
    access: ProjectAccess,
    Id(user): Id<UserId>,
) -> Result<Json<Permissions>, Error> {
    if user != access.user() {
        access.may(Permission::MembersRead).await?;
    }
    let mut db = access.db().await?;
    let member = store::member(&mut db, user).await?.ok_or(Error::NotFound)?;
    let role = store::role(&mut db, member.role_id)
        .await?
        .ok_or(Error::NotFound)?;
    Ok(Json(Permissions {
        permissions: role.permissions().into_iter().collect(),
        owner: role.owner,
        role: role.name,
    }))
}

/// Nobody gives, takes or removes what they do not have themselves. The owner role belongs to owners.
fn within_reach(access: &Member, role: &RoleRow) -> Result<(), Error> {
    if access.owner || (!role.owner && access.has_all(&role.permissions())) {
        Ok(())
    } else {
        Err(Error::PermissionDenied)
    }
}

/// Give a member another role.
///
/// Needs `roles.manage`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/members/{user_id}", tag = "People", params(("project" = String, Path), ("user_id" = UserId, Path)), request_body = GiveRole, responses(
    (status = 200, body = MemberRow),
    (status = 403, body = ErrorBody, description = "`permission_denied`: also when either role has a permission you do not have. `step_up_required`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`last_owner` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: no such role")
))]
pub async fn give_role(
    access: ProjectAccess,
    Id(user): Id<UserId>,
    Json(input): Json<GiveRole>,
) -> Result<Json<MemberRow>, Error> {
    access.may_change(Permission::RolesManage).await?;
    access.person.checked()?;
    let mut db = access.db_to_change().await?;
    let member = store::member(&mut db, user).await?.ok_or(Error::NotFound)?;
    let old = store::role(&mut db, member.role_id)
        .await?
        .ok_or(Error::NotFound)?;
    let new = store::role(&mut db, input.role_id)
        .await?
        .ok_or_else(|| Error::InvalidFields(vec![("role_id", "unknown")]))?;
    within_reach(&access, &old)?;
    within_reach(&access, &new)?;
    if old.id != new.id {
        if old.owner && store::is_only_owner(&mut db, user).await? {
            return Err(LAST_OWNER);
        }
        store::give_role(&mut db, user, new.id).await?;
        access
            .record(&mut db, Action::MemberRoleChanged, ("user", user.0))
            .await?;
    }
    let member = store::member(&mut db, user).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(member))
}

/// Remove a member, or leave the project yourself. Leaving works in every state of the project.
///
/// Needs `members.remove`, except for yourself.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/members/{user_id}", tag = "People", params(("project" = String, Path), ("user_id" = UserId, Path)), responses(
    (status = 204, description = "Gone, on every device at once"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`last_owner` or `project_archived`")
))]
pub async fn remove(member: Member, Id(user): Id<UserId>) -> Result<StatusCode, Error> {
    let leaving = user == member.user();
    let access = if leaving {
        ProjectAccess(member)
    } else {
        let access = member.enter()?;
        access.may_change(Permission::MembersRemove).await?;
        access
    };
    let mut db = if leaving {
        access.db().await?
    } else {
        access.db_to_change().await?
    };
    let found = store::member(&mut db, user).await?.ok_or(Error::NotFound)?;
    if !leaving {
        let role = store::role(&mut db, found.role_id)
            .await?
            .ok_or(Error::NotFound)?;
        within_reach(&access, &role)?;
    }
    if found.owner && store::is_only_owner(&mut db, user).await? {
        return Err(LAST_OWNER);
    }
    if !store::remove_member(&mut db, user).await? {
        return Err(Error::NotFound);
    }
    let action = if leaving {
        Action::MemberLeft
    } else {
        Action::MemberRemoved
    };
    access.record(&mut db, action, ("user", user.0)).await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

fn show(access: &Member, role: RoleRow) -> Role {
    let permissions = role.permissions();
    Role {
        yours_to_give: within_reach(access, &role).is_ok(),
        needs_two_step: needs_two_step(role.owner, &permissions),
        permissions: permissions.into_iter().collect(),
        id: role.id,
        name: role.name,
        description: role.description,
        owner: role.owner,
        members: role.members,
    }
}

/// Every role with its permissions.
///
/// Needs `members.read`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/roles", tag = "People", params(("project" = String, Path)), responses(
    (status = 200, body = Roles),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn roles(access: ProjectAccess) -> Result<Json<Roles>, Error> {
    access.may(Permission::MembersRead).await?;
    let mut db = access.db().await?;
    let roles = store::roles(&mut db).await?;
    Ok(Json(Roles {
        roles: roles.into_iter().map(|role| show(&access, role)).collect(),
    }))
}

struct Checked {
    name: String,
    description: String,
    permissions: BTreeSet<Permission>,
}

fn check_role(access: &Member, input: SaveRole) -> Result<Checked, Error> {
    let mut form = Form::default();
    let short = |text: String, most: usize| {
        if text.chars().count() > most {
            Err("too_long")
        } else {
            Ok(text)
        }
    };
    let name = fields::name(&input.name).and_then(|name| short(name, 40));
    let name = form.read("name", name);
    let description = match input.description.trim() {
        "" => Ok(String::new()),
        text if text.chars().count() > 160 => Err("too_long"),
        text => text
            .chars()
            .all(|letter| !letter.is_control())
            .then(|| text.to_owned())
            .ok_or("invalid_name"),
    };
    let description = form.read("description", description);
    let (Some(name), Some(description)) = (name, description) else {
        return Err(form.refuse());
    };
    // Without this one the project does not open, and the role would be useless.
    let mut permissions = BTreeSet::from([Permission::ProjectRead]);
    permissions.extend(input.permissions);
    if !access.has_all(&permissions) {
        return Err(Error::PermissionDenied);
    }
    Ok(Checked {
        name,
        description,
        permissions,
    })
}

const NAME_TAKEN: (&str, &str) = ("name", "taken");

/// Create a role.
///
/// Needs `roles.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/roles", tag = "People", params(("project" = String, Path)), request_body = SaveRole, responses(
    (status = 201, body = Role),
    (status = 403, body = ErrorBody, description = "`permission_denied`: also when it holds a permission you do not have"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`too_many`: a project has at most 50. Or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn add_role(
    access: ProjectAccess,
    Json(input): Json<SaveRole>,
) -> Result<(StatusCode, Json<Role>), Error> {
    access.may_change(Permission::RolesManage).await?;
    let new = check_role(&access, input)?;
    let mut db = access.db_to_count().await?;
    if store::count_roles(&mut db).await? >= store::MOST_ROLES {
        return Err(Error::Conflict(
            "too_many",
            "A project can have at most 50 roles.",
        ));
    }
    if store::role_name_is_taken(&mut db, &new.name, None).await? {
        return Err(Error::InvalidFields(vec![NAME_TAKEN]));
    }
    let id = store::add_role(&mut db, &new.name, &new.description, &new.permissions).await?;
    access
        .record(&mut db, Action::RoleCreated, ("role", id.0))
        .await?;
    let role = store::role(&mut db, id).await?.ok_or(Error::Internal)?;
    db.commit().await?;
    Ok((StatusCode::CREATED, Json(show(&access, role))))
}

const BUILT_IN: Error = Error::Conflict("built_in", "The owner role cannot be changed or removed.");

/// Change a role. It counts for everyone who has it from their next request.
///
/// Needs `roles.manage`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/roles/{role_id}", tag = "People", params(("project" = String, Path), ("role_id" = RoleId, Path)), request_body = SaveRole, responses(
    (status = 200, body = Role),
    (status = 403, body = ErrorBody, description = "`permission_denied`: also when it holds a permission you do not have. `step_up_required`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`built_in` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change_role(
    access: ProjectAccess,
    Id(id): Id<RoleId>,
    Json(input): Json<SaveRole>,
) -> Result<Json<Role>, Error> {
    access.may_change(Permission::RolesManage).await?;
    access.person.checked()?;
    let mut db = access.db_to_change().await?;
    let old = store::role(&mut db, id).await?.ok_or(Error::NotFound)?;
    if old.owner {
        return Err(BUILT_IN);
    }
    within_reach(&access, &old)?;
    let new = check_role(&access, input)?;
    if store::role_name_is_taken(&mut db, &new.name, Some(id)).await? {
        return Err(Error::InvalidFields(vec![NAME_TAKEN]));
    }
    store::change_role(&mut db, id, &new.name, &new.description, &new.permissions).await?;
    access
        .record(&mut db, Action::RoleChanged, ("role", id.0))
        .await?;
    let role = store::role(&mut db, id).await?.ok_or(Error::NotFound)?;
    db.commit().await?;
    Ok(Json(show(&access, role)))
}

/// Delete a role that nobody has.
///
/// Needs `roles.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/roles/{role_id}", tag = "People", params(("project" = String, Path), ("role_id" = RoleId, Path)), responses(
    (status = 204, description = "Deleted. Waiting invitations for it stop working"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`role_in_use`, `built_in` or `project_archived`")
))]
pub async fn delete_role(access: ProjectAccess, Id(id): Id<RoleId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::RolesManage).await?;
    let mut db = access.db_to_change().await?;
    let role = store::role(&mut db, id).await?.ok_or(Error::NotFound)?;
    if role.owner {
        return Err(BUILT_IN);
    }
    within_reach(&access, &role)?;
    if role.members > 0 {
        return Err(Error::Conflict(
            "role_in_use",
            "Someone still has this role. Give them another one first.",
        ));
    }
    store::delete_role(&mut db, id).await?;
    access
        .record(&mut db, Action::RoleDeleted, ("role", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Waiting invitations, newest first.
///
/// Needs `members.invite`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/invitations", tag = "People", params(("project" = String, Path)), responses(
    (status = 200, body = Invitations),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list_invitations(access: ProjectAccess) -> Result<Json<Invitations>, Error> {
    access.may(Permission::MembersInvite).await?;
    let mut db = access.db().await?;
    Ok(Json(Invitations {
        invitations: store::invitations(&mut db).await?,
    }))
}

/// Invite an address. An older invitation for it stops working.
///
/// Needs `members.invite`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/invitations", tag = "People", params(("project" = String, Path)), request_body = Invite, responses(
    (status = 201, body = Invitation),
    (status = 403, body = ErrorBody, description = "`permission_denied`: also when the role has a permission you do not have. `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`already_member` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn invite(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<Invite>,
) -> Result<(StatusCode, Json<Invitation>), Error> {
    access.may_change(Permission::MembersInvite).await?;
    let mut form = Form::default();
    let Some(email) = form.read("email", Email::parse(&input.email)) else {
        return Err(form.refuse());
    };
    access.person.checked()?;
    app.limit("invite", &access.user().0.to_string(), 20, HOUR)
        .await?;
    let mut db = access.db_to_change().await?;
    let role = store::role(&mut db, input.role_id)
        .await?
        .ok_or_else(|| Error::InvalidFields(vec![("role_id", "unknown")]))?;
    within_reach(&access, &role)?;
    if role.owner {
        return Err(Error::PermissionDenied);
    }
    if store::address_is_member(&mut db, &email).await? {
        return Err(Error::Conflict(
            "already_member",
            "This address already belongs to the project.",
        ));
    }
    let id = store::invite(&mut db, &email, role.id, access.user()).await?;
    let project = db.project;
    let mail = Mail::Invitation {
        project,
        invitation: id,
    };
    outbox::add(&mut db, mail).await?;
    access
        .record(&mut db, Action::MemberInvited, ("invitation", id.0))
        .await?;
    let invitation = store::invitation(&mut db, id)
        .await?
        .ok_or(Error::Internal)?;
    db.commit().await?;
    Ok((StatusCode::CREATED, Json(invitation)))
}

/// Cancel an invitation.
///
/// Needs `members.invite`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/invitations/{invitation_id}", tag = "People", params(("project" = String, Path), ("invitation_id" = InvitationId, Path)), responses(
    (status = 204, description = "Its link no longer works"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn cancel_invitation(
    access: ProjectAccess,
    Id(id): Id<InvitationId>,
) -> Result<StatusCode, Error> {
    access.may_change(Permission::MembersInvite).await?;
    let mut db = access.db_to_change().await?;
    if !store::delete_invitation(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    access
        .record(&mut db, Action::InvitationCancelled, ("invitation", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The person who opens the link, if somebody is signed in.
pub struct MaybeCurrent(Option<Current>);

impl FromRequestParts<App> for MaybeCurrent {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        match AnySession::from_request_parts(parts, app).await {
            Ok(AnySession(current)) => Ok(Self(Some(current))),
            Err(Error::NotSignedIn) => Ok(Self(None)),
            Err(error) => Err(error),
        }
    }
}

/// What an invitation is for. Nothing changes yet.
#[utoipa::path(post, path = "/api/v1/invitations/inspect", tag = "People", request_body = TokenOnly, responses(
    (status = 200, body = InvitationDetails),
    (status = 410, body = ErrorBody, description = "`link_invalid`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn inspect(
    State(app): State<App>,
    client: Client,
    MaybeCurrent(current): MaybeCurrent,
    Json(input): Json<TokenOnly>,
) -> Result<Json<InvitationDetails>, Error> {
    app.limit_network("invitation", &client, 30, HOUR).await?;
    let details = invitations::inspect(&app, &input.token, current.as_ref()).await?;
    Ok(Json(details))
}

/// Join with your account, or with a new one made here.
#[utoipa::path(post, path = "/api/v1/invitations/accept", tag = "People", request_body = Accept, responses(
    (status = 200, body = Joined),
    (status = 401, body = ErrorBody, description = "`not_signed_in`: the address has an account, so sign in first"),
    (status = 409, body = ErrorBody, description = "`other_address`"),
    (status = 410, body = ErrorBody, description = "`link_invalid`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`. The link still works"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn accept(
    State(app): State<App>,
    client: Client,
    MaybeCurrent(current): MaybeCurrent,
    Json(input): Json<Accept>,
) -> Result<(HeaderMap, Json<Joined>), Error> {
    app.limit_network("invitation-accept", &client, 10, HOUR)
        .await?;
    let accepted = invitations::accept(&app, &client, current.as_ref(), input).await?;
    let headers = match &accepted.signed_in {
        Some(signed_in) => welcome_cookies(&app, signed_in)?,
        None => HeaderMap::new(),
    };
    Ok((
        headers,
        Json(Joined {
            project: accepted.project,
        }),
    ))
}

/// Say no. The people of the project see it in their activity list.
#[utoipa::path(post, path = "/api/v1/invitations/decline", tag = "People", request_body = TokenOnly, responses(
    (status = 204, description = "Declined"),
    (status = 410, body = ErrorBody, description = "`link_invalid`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn decline(
    State(app): State<App>,
    client: Client,
    Json(input): Json<TokenOnly>,
) -> Result<StatusCode, Error> {
    app.limit_network("invitation-accept", &client, 10, HOUR)
        .await?;
    invitations::decline(&app, &client, &input.token).await?;
    Ok(StatusCode::NO_CONTENT)
}
