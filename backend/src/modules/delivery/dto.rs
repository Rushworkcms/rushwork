use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::modules::{
    api_keys::dto::Kind,
    media::dto::{MediaKind, Size},
    projects::ids::{EntryId, MediaId},
    websites::dto::EnvironmentKind,
};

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

/// A file as websites get it, inside an entry or by its ID.
#[derive(Clone, Serialize, ToSchema)]
pub struct DeliveredFile {
    pub id: MediaId,
    pub kind: Option<MediaKind>,
    #[schema(example = "Harbour at night.jpg")]
    pub name: String,
    #[schema(example = "image/jpeg")]
    pub content_type: Option<String>,
    pub bytes: i64,
    /// Everyone who knows this address can read the file. Its content never changes.
    /// Of a private file, which only drafts show, it ends after 30 minutes.
    pub url: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// From small to large. Empty when the picture is small or moves.
    pub sizes: Vec<Size>,
    /// A still picture of a video.
    pub poster: Option<String>,
    /// How long a video or a sound takes.
    pub seconds: Option<i32>,
    /// What it shows, in the language you asked for or in the main one.
    pub description: Option<String>,
    /// A text for below it, in the language you asked for or in the main one.
    pub caption: Option<String>,
}

/// A picture for links to a page.
#[derive(Serialize, ToSchema)]
pub struct SharePicture {
    pub url: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// From small to large. Empty when the picture is small or moves.
    pub sizes: Vec<Size>,
    /// What it shows, by language.
    pub descriptions: BTreeMap<String, String>,
}

/// Texts for pages that have none of their own.
#[derive(Serialize, ToSchema)]
pub struct DeliveredSite {
    /// Missing until somebody saved one in the settings of the project.
    #[schema(example = "Example site")]
    pub name: Option<String>,
    /// Put the title of the page in the place of `{title}`.
    #[schema(example = "{title} | Example site")]
    pub title_pattern: String,
    /// By language.
    pub descriptions: BTreeMap<String, String>,
    pub share_picture: Option<SharePicture>,
    /// Whether search engines may list your website. Always false outside production. Rushwork only tells you, your website has to follow it.
    pub search_engines: bool,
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
    /// The keys of the fields you need, with commas between them. Everything comes when it is missing.
    /// Entries that others point to always come whole.
    #[param(value_type = Option<String>, example = "title,slug")]
    pub fields: Option<BTreeSet<String>>,
}

#[derive(Debug, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct InLanguage {
    /// The main language when it is missing.
    #[param(example = "en")]
    pub language: Option<String>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartExplorer {
    pub environment: EnvironmentKind,
}

/// Works like a key that reads published content, but only from the Studio and only as long as you are signed in.
#[derive(Serialize, ToSchema)]
pub struct ExplorerPass {
    #[schema(example = "rw_exp_...")]
    pub pass: String,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub ends_at: OffsetDateTime,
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
