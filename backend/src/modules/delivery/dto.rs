use serde::Serialize;
use serde_json::{Map, Value};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::modules::{api_keys::dto::Kind, projects::ids::EntryId, websites::dto::EnvironmentKind};

#[derive(Serialize, ToSchema)]
pub struct KeyCheck {
    pub project: String,
    pub environment: EnvironmentKind,
    pub kind: Kind,
    /// Whether this key reads drafts instead of what is published.
    pub drafts: bool,
}

/// An entry as websites get it. A field that points to an entry holds the same, with `content` only as deep as you asked for.
#[derive(Serialize, ToSchema)]
pub struct DeliveredEntry {
    pub id: EntryId,
    /// The key of its content type.
    #[schema(example = "article")]
    pub r#type: String,
    pub slug: Option<String>,
    /// An entry that another one points to comes in the main language when it is not translated.
    #[schema(example = "en")]
    pub language: String,
    /// Every language it is published in.
    pub languages: Vec<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub first_published_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    /// The values by the keys of their fields. An empty field is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub content: Option<Map<String, Value>>,
}

#[derive(Serialize, ToSchema)]
pub struct DeliveredEntries {
    pub entries: Vec<DeliveredEntry>,
    pub page: i64,
    pub per_page: i64,
    /// On all pages together.
    pub total: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct DeliveredLanguage {
    #[schema(example = "en")]
    pub code: String,
    pub main: bool,
}

#[derive(Serialize, ToSchema)]
pub struct DeliveredLanguages {
    pub languages: Vec<DeliveredLanguage>,
}

/// What every request for content understands.
#[derive(Debug, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Reading {
    /// The main language when it is missing.
    #[param(example = "en")]
    pub language: Option<String>,
    /// How many levels of entries that others point to come with their content, from 0 to 3.
    #[param(minimum = 0, maximum = 3, default = 0)]
    pub include: u8,
}

/// Besides these, `where.price=10` finds a value, and `where.price.from=5` and `where.price.to=20` a range.
#[derive(Debug, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Listing {
    #[param(minimum = 1, maximum = 1000, default = 1)]
    pub page: i64,
    #[param(minimum = 1, maximum = 100, default = 20)]
    pub per_page: i64,
    /// The key of a field, with `-` in front for the largest first. The newest entry comes first when it is missing.
    #[param(example = "-date")]
    pub sort: Option<String>,
}
