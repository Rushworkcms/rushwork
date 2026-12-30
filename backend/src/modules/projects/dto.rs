use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::{
    access::State,
    ids::{KeyId, WebsiteId},
    permission::Permission,
};
use crate::modules::{
    audit::ProjectEvent,
    websites::dto::{EnvironmentKind, Place},
};

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateProject {
    #[schema(example = "Example site")]
    pub name: String,
    /// Optional. Only the hostname.
    #[schema(example = "www.example.com")]
    pub website: Option<String>,
    /// For the people who work on it, at most 160 characters.
    #[serde(default)]
    pub description: String,
    /// Production and development are always there.
    #[serde(default)]
    pub staging: bool,
    /// The website that shows drafts, for development. Only `http://localhost` with a port, because no other name is proven yet.
    #[schema(example = "http://localhost:4000")]
    pub preview_origin: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeProject {
    pub name: Option<String>,
    /// At most 160 characters. Empty removes it.
    pub description: Option<String>,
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
    /// `next` of the page before.
    pub after: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// The one where something happened last comes first.
    #[default]
    LastActivity,
    /// The newest comes first.
    Created,
    Name,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct ProjectsQuery {
    /// A part of the name.
    pub search: Option<String>,
    pub state: Option<State>,
    #[serde(default)]
    #[param(inline)]
    pub sort: Sort,
    /// `next` of the page before. It belongs to one order.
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
    pub state: State,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub state_since: OffsetDateTime,
    pub role: String,
    pub owner: bool,
    /// What you may do there. The server decides again each time.
    pub permissions: Vec<Permission>,
    pub members: i64,
    /// The first one in production. Missing when there is none, or when your role does not include websites.
    #[schema(example = "www.example.com")]
    pub website: Option<String>,
    /// The highest one that a working key can read. Development until there is one.
    pub environment: EnvironmentKind,
    /// The newest event in its log.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub last_activity_at: OffsetDateTime,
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

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct NameSearch {
    /// A part of the name.
    pub search: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectName {
    /// The page address. It never changes.
    #[schema(example = "example-site-7k2m")]
    pub slug: String,
    pub name: String,
    pub state: State,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectNames {
    pub projects: Vec<ProjectName>,
    /// There are more than these.
    pub more: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Projects {
    pub projects: Vec<ProjectRow>,
    /// More projects follow. Ask again with this as `after`.
    pub next: Option<String>,
    /// Only those you own, and only while they can be restored. Empty for a search, and on every page but the first.
    pub deleted: Vec<DeletedProject>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectDetails {
    pub slug: String,
    pub name: String,
    pub description: String,
    /// `active` or `archived`
    pub state: State,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub state_since: OffsetDateTime,
    pub role: String,
    pub owner: bool,
    /// What you may do here. The server decides again each time.
    pub permissions: Vec<Permission>,
    pub owners: Vec<String>,
    /// The archived ones too.
    pub environments: Vec<Place>,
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
    /// Those that are open, the highest first.
    pub environments: Vec<EnvironmentKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<ContentOverview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub people: Option<PeopleOverview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub websites: Option<WebsitesOverview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keys: Option<KeysOverview>,
    /// The last 5 events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recent: Option<Vec<ProjectEvent>>,
}

#[derive(Serialize, ToSchema)]
pub struct ContentOverview {
    /// When production last changed.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub published_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MainWebsite {
    pub id: WebsiteId,
    #[schema(example = "www.example.com")]
    pub host: String,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct PeopleOverview {
    pub members: i64,
    pub waiting_invitations: i64,
    pub without_two_step: i64,
}

#[derive(Serialize, ToSchema)]
pub struct WebsitesOverview {
    /// The first one in production.
    pub main: Option<MainWebsite>,
    pub total: i64,
    pub verified: i64,
    /// Their DNS record is gone. They lose access at `ends_at`.
    pub missing: Vec<MissingWebsite>,
}

#[derive(Serialize, ToSchema)]
pub struct KeysOverview {
    /// Those that work.
    pub total: i64,
    /// Those that work in production.
    pub for_production: i64,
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
    pub state: State,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub state_since: OffsetDateTime,
    pub owners: Vec<String>,
    pub members: i64,
}

#[derive(Serialize, ToSchema)]
pub struct ServerProjects {
    pub projects: Vec<ServerProject>,
    /// More projects follow. Ask again with this as `after`.
    pub next: Option<String>,
}
