use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    ids::{KeyId, WebsiteId},
    permission::Permission,
};

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProject {
    #[schema(example = "Example site")]
    pub name: String,
    /// Optional. Only the hostname.
    #[schema(example = "www.example.com")]
    pub website: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct RenameProject {
    pub name: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteProject {
    /// The name of the project, typed by hand.
    pub name: String,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct After {
    /// The page address of the last project you have.
    pub after: Option<String>,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct Before {
    /// The ID of the last event you have.
    pub before: Option<Uuid>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectRow {
    /// The page address. It never changes.
    #[schema(example = "example-site-7k2m")]
    pub slug: String,
    pub name: String,
    /// `active`, `archived` or `suspended`
    pub state: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub state_since: OffsetDateTime,
    pub role: String,
    pub owner: bool,
    pub members: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub joined_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct DeletedProject {
    pub slug: String,
    pub name: String,
    pub deleted_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub erase_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct Projects {
    pub projects: Vec<ProjectRow>,
    /// More projects follow. Ask again with `after`.
    pub more: bool,
    /// Only those you own, and only while they can be restored.
    pub deleted: Vec<DeletedProject>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectDetails {
    pub slug: String,
    pub name: String,
    /// `active` or `archived`
    pub state: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub state_since: OffsetDateTime,
    pub role: String,
    pub owner: bool,
    /// What you may do here. The server decides again each time.
    pub permissions: Vec<Permission>,
    pub owners: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Erased {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub erase_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MissingWebsite {
    pub id: WebsiteId,
    pub host: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct EndingKey {
    pub id: KeyId,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
}

/// A part that you may not see is absent.
#[derive(Default, Serialize, ToSchema)]
pub struct Overview {
    pub environments: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub people: Option<PeopleOverview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub websites: Option<WebsitesOverview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<KeysOverview>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PeopleOverview {
    pub members: i64,
    pub waiting_invitations: i64,
    pub without_two_step: i64,
}

#[derive(Serialize, ToSchema)]
pub struct WebsitesOverview {
    pub total: i64,
    pub verified: i64,
    /// Their DNS record is gone. They lose access at `ends_at`.
    pub missing: Vec<MissingWebsite>,
}

#[derive(Serialize, ToSchema)]
pub struct KeysOverview {
    pub total: i64,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_used_at: Option<OffsetDateTime>,
    /// Within 14 days.
    pub ending: Vec<EndingKey>,
}

#[derive(Serialize, ToSchema)]
pub struct ServerProject {
    pub slug: String,
    pub name: String,
    /// `active`, `archived` or `suspended`
    pub state: &'static str,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub state_since: OffsetDateTime,
    pub owners: Vec<String>,
    pub members: i64,
}

#[derive(Serialize, ToSchema)]
pub struct ServerProjects {
    pub projects: Vec<ServerProject>,
    /// More projects follow. Ask again with `after`.
    pub more: bool,
}
