use serde::{Deserialize, Serialize};
use sqlx::types::Json;
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::modules::projects::ids::{EnvironmentId, ReleaseId, WebsiteId};

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum EnvironmentKind {
    Production,
    Development,
    Staging,
}

/// An environment without its numbers. Every page of a project reads these.
#[derive(Serialize, sqlx::FromRow, ToSchema)]
pub struct Place {
    pub id: EnvironmentId,
    pub kind: EnvironmentKind,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub archived_at: Option<OffsetDateTime>,
    /// Whether a website of this environment can show drafts in the Studio.
    pub preview_works: bool,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Environment {
    pub id: EnvironmentId,
    pub kind: EnvironmentKind,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub archived_at: Option<OffsetDateTime>,
    /// The website that shows drafts in the Studio.
    #[schema(example = "https://www.example.com")]
    pub preview_origin: Option<String>,
    /// False when that website is no longer a verified one of this environment, for example because it moved.
    pub preview_works: bool,
    pub websites: i64,
    /// Those that still work.
    pub keys: i64,
    /// Entries that somebody published here, in any language.
    /// Missing without `content.read`, like the next one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub published: Option<i64>,
    #[serde(
        with = "time::serde::rfc3339::option",
        skip_serializing_if = "Option::is_none"
    )]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub published_at: Option<OffsetDateTime>,
    /// The content types that its websites get. Missing before the first release, and for development, which always uses the newest.
    #[schema(value_type = Option<ReleasedTypes>)]
    pub released: Option<Json<ReleasedTypes>>,
    /// The last release that went there, whatever became of it.
    #[schema(value_type = Option<LastRelease>)]
    pub last_release: Option<Json<LastRelease>>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct ReleasedTypes {
    /// How many types and components.
    pub types: i64,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    pub by: Option<String>,
    /// Missing for the types that an environment had before there were releases.
    pub release: Option<ReleaseId>,
    /// The number of that release.
    pub number: Option<i32>,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct LastRelease {
    pub id: ReleaseId,
    pub number: i32,
    /// `waiting`, `running`, `finished` or `failed`.
    pub state: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub started_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct Environments {
    pub environments: Vec<Environment>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeEnvironment {
    /// `https://` and a verified website of this environment. Development also takes `http://localhost` with a port.
    /// Missing or empty turns previews off.
    #[serde(default)]
    pub preview_origin: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum WebsiteState {
    /// The DNS record was not found yet.
    Waiting,
    /// The record is right, and another project on this server already has the name.
    Taken,
    Verified,
    /// The record did not come within 7 days, or was gone for 7 days.
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Found {
    Nothing,
    /// TXT records, but not this one.
    Other,
    /// The DNS servers did not answer.
    NoAnswer,
    /// The DNS servers gave different answers, so the change is still spreading.
    Disagree,
}

#[derive(Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct Website {
    pub id: WebsiteId,
    #[schema(example = "www.example.com")]
    pub host: String,
    /// How visitors see a name with letters outside a to z.
    #[sqlx(skip)]
    pub readable: Option<String>,
    /// For the lists of the people in the project. Often empty.
    pub name: String,
    /// The one that the list of projects shows. At most one in a project.
    pub main: bool,
    pub environment: EnvironmentKind,
    pub state: WebsiteState,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub wait_ends_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub verified_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub checked_at: Option<OffsetDateTime>,
    /// What the last check found instead of the record. Empty when it was right.
    pub found: Option<Found>,
    /// Verified, but the record is gone. Access ends 7 days later.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub missing_since: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub ended_at: Option<OffsetDateTime>,
    /// Whether it answered over HTTPS. Empty until it was asked.
    pub answers: Option<bool>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub answer_checked_at: Option<OffsetDateTime>,
    /// The name of the TXT record.
    #[schema(example = "_rushwork-challenge.www.example.com")]
    pub record_name: String,
    /// The value of the TXT record. Public, like all of DNS.
    pub record_value: String,
}

#[derive(Serialize, ToSchema)]
pub struct Websites {
    pub websites: Vec<Website>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AddWebsite {
    /// Only the hostname.
    #[schema(example = "www.example.com")]
    pub host: String,
    /// For your own lists, such as `Shop`.
    #[serde(default)]
    pub name: String,
    pub environment: EnvironmentKind,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeWebsite {
    /// Empty takes the name away. What is missing here stays as it is.
    pub name: Option<String>,
    /// `true` takes the place of the main website before it.
    pub main: Option<bool>,
    /// The environment that its pages read from now on. The DNS proof stays valid.
    pub environment: Option<EnvironmentKind>,
}
