use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::modules::{projects::ids::KeyId, websites::dto::EnvironmentKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Kind {
    /// For a program on a server. Refused when it comes from a browser.
    Secret,
    /// For code in the browser. Everyone can see it there.
    Public,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
pub enum Lifetime {
    #[serde(rename = "90_days")]
    Days90,
    #[serde(rename = "180_days")]
    Days180,
    #[serde(rename = "1_year")]
    Year,
    #[serde(rename = "no_end")]
    NoEnd,
}

impl Lifetime {
    pub const fn days(self) -> Option<i32> {
        match self {
            Self::Days90 => Some(90),
            Self::Days180 => Some(180),
            Self::Year => Some(365),
            Self::NoEnd => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
pub enum OldKeyWorks {
    #[serde(rename = "1_hour")]
    Hour,
    #[serde(rename = "1_day")]
    Day,
    #[serde(rename = "7_days")]
    Week,
}

impl OldKeyWorks {
    pub const fn hours(self) -> i32 {
        match self {
            Self::Hour => 1,
            Self::Day => 24,
            Self::Week => 7 * 24,
        }
    }
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateKey {
    #[schema(example = "Website, server")]
    pub name: String,
    pub kind: Kind,
    pub environment: EnvironmentKind,
    /// Read drafts too. Only for secret keys.
    pub drafts: bool,
    pub lifetime: Lifetime,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceKey {
    pub old_key_works: OldKeyWorks,
}

#[derive(Serialize, ToSchema)]
pub struct Key {
    pub id: KeyId,
    pub name: String,
    pub kind: Kind,
    pub environment: EnvironmentKind,
    /// The start of the key. The rest is never shown again.
    #[schema(example = "rw_sec_EXAMPLE1...")]
    pub shown: String,
    pub drafts: bool,
    pub created_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_used_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub ends_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct Keys {
    pub keys: Vec<Key>,
}

#[derive(Serialize, ToSchema)]
pub struct NewKey {
    #[serde(flatten)]
    pub details: Key,
    /// The whole key. This is the only time it is shown.
    pub key: String,
}
