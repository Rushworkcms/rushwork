use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::modules::projects::ids::MediaId;

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema, sqlx::Type,
)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum MediaKind {
    /// JPEG, PNG, WebP or GIF.
    Image,
    /// MP4 or WebM.
    Video,
    /// MP3, M4A, Ogg or WAV.
    Audio,
    /// PDF or ZIP. Browsers save these instead of showing them.
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum MediaState {
    /// The upload has not ended.
    Waiting,
    /// The worker looks at the file.
    Checking,
    Ready,
    /// See `problem`. It is removed after a day.
    Refused,
}

/// A smaller copy of a picture.
#[derive(Clone, Serialize, ToSchema)]
pub struct Size {
    #[schema(example = 640)]
    pub width: i32,
    pub url: String,
}

#[derive(Clone, Serialize, ToSchema)]
pub struct Media {
    pub id: MediaId,
    #[schema(example = "Harbour at night.jpg")]
    pub name: String,
    pub state: MediaState,
    /// Why it was refused: `unknown_kind`, `incomplete`, `picture_too_large`, `too_many_pixels` or `broken_picture`.
    pub problem: Option<String>,
    pub bytes: i64,
    pub kind: Option<MediaKind>,
    #[schema(example = "image/jpeg")]
    pub content_type: Option<String>,
    /// Everyone who knows this address can read the file. Its content never changes.
    pub url: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// From small to large. Empty when the picture is small or moves.
    pub sizes: Vec<Size>,
    /// What the picture shows, by language, for people who do not see it.
    pub descriptions: BTreeMap<String, String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub uploaded_at: OffsetDateTime,
    pub uploaded_by: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct MediaList {
    pub media: Vec<Media>,
    pub more: bool,
    /// The largest file this server takes. Missing when it has no storage, so nothing can be uploaded.
    pub most_bytes: Option<u64>,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct MediaQuery {
    /// Words in the name.
    pub q: Option<String>,
    /// Kinds, with commas between them.
    #[param(example = "image,video")]
    pub kinds: Option<String>,
    /// At most 200 IDs, with commas between them. Files that are not ready are included.
    pub ids: Option<String>,
    /// The last ID of the page before.
    pub after: Option<MediaId>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartUpload {
    #[schema(example = "Harbour at night.jpg")]
    pub name: String,
    /// The exact size. The storage takes nothing else.
    pub bytes: u64,
}

#[derive(Serialize, ToSchema)]
pub struct Upload {
    pub id: MediaId,
    /// Send the file here with `PUT` within 15 minutes, without cookies. Then call `uploaded`.
    pub url: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeMedia {
    pub name: String,
    /// By language. A language without a text is removed.
    #[serde(default)]
    pub descriptions: BTreeMap<String, String>,
}
