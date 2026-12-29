use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::modules::projects::ids::{EnvironmentId, WebsiteId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum EnvironmentKind {
    Production,
    Development,
    Staging,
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
    pub websites: i64,
    /// Those that still work.
    pub keys: i64,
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
    pub environment: EnvironmentKind,
}
