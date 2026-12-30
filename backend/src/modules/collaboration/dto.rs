use secrecy::SecretString;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::modules::{
    auth::domain::ids::UserId,
    projects::{
        ids::{InvitationId, RoleId},
        permission::Permission,
    },
};

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MemberRow {
    pub id: UserId,
    pub name: String,
    pub email: String,
    pub role_id: RoleId,
    pub role: String,
    pub owner: bool,
    pub two_step: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub joined_at: OffsetDateTime,
    /// The day they last opened this project, in UTC. It says nothing about other projects.
    #[schema(value_type = Option<String>, format = Date, example = "2026-12-29")]
    pub seen_on: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Members {
    pub members: Vec<MemberRow>,
    /// More members follow. Ask again with `after`.
    pub more: bool,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct AfterMember {
    /// The ID of the last member you have.
    pub after: Option<UserId>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct GiveRole {
    pub role_id: RoleId,
}

#[derive(Serialize, ToSchema)]
pub struct Permissions {
    pub role: String,
    pub owner: bool,
    pub permissions: Vec<Permission>,
}

#[derive(Serialize, ToSchema)]
pub struct Role {
    pub id: RoleId,
    pub name: String,
    pub description: String,
    /// The owner role has every permission and cannot be changed.
    pub owner: bool,
    pub members: i64,
    pub permissions: Vec<Permission>,
    /// Whether people with this role must use two-step codes.
    pub needs_two_step: bool,
    /// Whether you may give this role to somebody.
    pub yours_to_give: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Roles {
    pub roles: Vec<Role>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveRole {
    #[schema(example = "Translator")]
    pub name: String,
    pub description: String,
    pub permissions: Vec<Permission>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Invite {
    pub email: String,
    pub role_id: RoleId,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Invitation {
    pub id: InvitationId,
    pub email: String,
    pub role: String,
    pub invited_by: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub expires_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct Invitations {
    pub invitations: Vec<Invitation>,
}

/// Who the visitor is, seen from the invitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Visitor {
    /// Signed in with the invited address.
    Ready,
    /// Signed in with another address.
    OtherAddress,
    /// Not signed in, and the invited address has an account.
    SignIn,
    /// Not signed in, and the invited address has no account yet.
    NewAccount,
}

#[derive(Serialize, ToSchema)]
pub struct InvitationDetails {
    pub project: String,
    pub role: String,
    pub invited_by: String,
    /// Not the whole address, because the link may have been passed on.
    #[schema(example = "ne***@example.com")]
    pub address: String,
    pub visitor: Visitor,
    pub needs_two_step: bool,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Accept {
    #[schema(value_type = String)]
    pub token: SecretString,
    /// Only for a new account.
    pub name: Option<String>,
    /// Only for a new account.
    #[schema(value_type = Option<String>)]
    pub password: Option<SecretString>,
}

#[derive(Serialize, ToSchema)]
pub struct Joined {
    /// The page address of the project.
    pub project: String,
}
