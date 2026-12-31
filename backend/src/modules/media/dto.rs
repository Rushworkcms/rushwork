use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::modules::{
    content::dto::EntryRow,
    projects::ids::{FileVersionId, FolderId, MediaId},
    websites::dto::EnvironmentKind,
};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Visibility {
    /// Only people in the project, and websites that show drafts, get an address, and it ends after 30 minutes.
    Private,
    /// Everyone who knows the address can read the file.
    Public,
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
    /// Why it was refused: `unknown_kind`, `incomplete`, `picture_too_large`, `too_many_pixels`, `broken_picture`, `broken_archive`,
    /// `unsafe_archive`, `archive_too_large`, `has_macros`, `not_an_office_file`, `infected`, `not_scannable` or `storage_full`.
    pub problem: Option<String>,
    pub bytes: i64,
    pub kind: Option<MediaKind>,
    #[schema(example = "image/jpeg")]
    pub content_type: Option<String>,
    pub visibility: Visibility,
    /// Of a public file, this address stays the same. Of a private one, it ends after 30 minutes. What it opens never changes.
    pub url: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    /// From small to large. Empty when the picture is small or moves.
    pub sizes: Vec<Size>,
    /// A still picture of a video.
    pub poster: Option<String>,
    /// How long a video or a sound takes.
    pub seconds: Option<i32>,
    /// What the picture shows, by language, for people who do not see it.
    pub descriptions: BTreeMap<String, String>,
    /// What websites may show below it, by language.
    pub captions: BTreeMap<String, String>,
    /// For the people in the project. Websites never get it.
    pub note: String,
    pub tags: Vec<String>,
    /// Empty when it is in no folder.
    pub folder: Option<FolderId>,
    /// Goes up with every change.
    pub revision: i32,
    /// SHA-256 of the file as it was uploaded.
    pub checksum: Option<String>,
    /// When the virus scanner found nothing. Empty when it never looked.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub scanned_at: Option<OffsetDateTime>,
    /// The virus scanner does not answer. The file is looked at as soon as it does.
    pub waits_for_scanner: bool,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub uploaded_at: OffsetDateTime,
    pub uploaded_by: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub deleted_at: Option<OffsetDateTime>,
    /// When a deleted file is erased for good.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub erase_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct MediaList {
    pub media: Vec<Media>,
    pub more: bool,
    /// The largest file this server takes. Missing when it has no storage, so nothing can be uploaded.
    pub most_bytes: Option<u64>,
    /// Whether this server looks for viruses in every file.
    pub scans: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum MediaSort {
    #[default]
    Newest,
    Name,
    Largest,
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
    /// Only files that lie directly in this folder.
    pub folder: Option<FolderId>,
    /// Only files in no folder.
    #[serde(default)]
    pub unfiled: bool,
    pub tag: Option<String>,
    pub visibility: Option<Visibility>,
    /// What was deleted in the last 30 days, the newest first. Goes only with `q` and `after`.
    #[serde(default)]
    pub trash: bool,
    #[serde(default)]
    pub sort: MediaSort,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartUpload {
    #[schema(example = "Harbour at night.jpg")]
    pub name: String,
    /// The exact size. The storage takes nothing else.
    pub bytes: u64,
    pub folder: Option<FolderId>,
    /// The file that gets this content. Call `replace` when it is ready. Needs `media.replace`.
    pub replaces: Option<MediaId>,
}

#[derive(Serialize, ToSchema)]
pub struct Upload {
    pub id: MediaId,
    /// Send the file here with `PUT` within 15 minutes, without cookies. Then call `uploaded`.
    /// Missing for a file over 64 MB, which goes in parts.
    pub url: Option<String>,
    /// Ask for the address of each part, send them in any order, then call `uploaded`.
    pub parts: Option<Parts>,
}

#[derive(Serialize, ToSchema)]
pub struct Parts {
    pub count: u64,
    /// Of every part but the last, which holds the rest.
    #[schema(example = 16777216)]
    pub bytes: u64,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct AskForPart {
    /// Starts with 1.
    pub number: u64,
}

#[derive(Serialize, ToSchema)]
pub struct PartAddress {
    /// Send this part here with `PUT` within 15 minutes, without cookies.
    pub url: String,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeMedia {
    pub name: String,
    /// By language. A language without a text is removed.
    #[serde(default)]
    pub descriptions: BTreeMap<String, String>,
    /// By language. Stays as it is when it is missing, like everything below.
    pub captions: Option<BTreeMap<String, String>>,
    pub note: Option<String>,
    pub tags: Option<Vec<String>>,
    /// The one you read. If somebody changed the file since then, nothing is saved.
    pub revision: Option<i32>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeVisibility {
    pub visibility: Visibility,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ReplaceMedia {
    /// The ID of the upload with the new content.
    pub with: MediaId,
}

/// Where a file is used.
#[derive(Serialize, ToSchema)]
pub struct MediaUses {
    pub entries: Vec<EntryRow>,
    pub more: bool,
    /// Environments whose websites get an entry with this file.
    pub live_in: Vec<EnvironmentKind>,
    /// Links to the website show it.
    pub is_share_picture: bool,
}

/// What a file held before it was replaced.
#[derive(Serialize, ToSchema)]
pub struct FileVersion {
    pub id: FileVersionId,
    /// The address from then. It stays open until this version is erased.
    pub url: Option<String>,
    pub visibility: Visibility,
    pub bytes: i64,
    pub content_type: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub uploaded_at: OffsetDateTime,
    pub uploaded_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub replaced_at: OffsetDateTime,
    pub replaced_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub erase_at: OffsetDateTime,
}

#[derive(Serialize, ToSchema)]
pub struct FileVersions {
    pub versions: Vec<FileVersion>,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Folder {
    pub id: FolderId,
    /// Empty for a folder at the top.
    pub parent: Option<FolderId>,
    #[schema(example = "Harbour")]
    pub name: String,
    /// Those that lie directly in it.
    pub files: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MediaCounts {
    pub all: i64,
    pub image: i64,
    pub video: i64,
    pub audio: i64,
    pub file: i64,
    /// In no folder.
    pub unfiled: i64,
    pub trash: i64,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Tag {
    pub name: String,
    pub files: i64,
}

#[derive(Serialize, ToSchema)]
pub struct MediaTree {
    /// All of them, by name.
    pub folders: Vec<Folder>,
    pub counts: MediaCounts,
    /// The 200 most used ones.
    pub tags: Vec<Tag>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveFolder {
    pub name: String,
    /// Missing for a folder at the top.
    pub parent: Option<FolderId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum BulkAction {
    /// Into `folder`, or out of every folder.
    Move,
    AddTags,
    RemoveTags,
    Trash,
    Restore,
    /// For good. Only files in the trash.
    Erase,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Bulk {
    pub action: BulkAction,
    /// At most 100.
    pub ids: Vec<MediaId>,
    pub folder: Option<FolderId>,
    #[serde(default)]
    pub tags: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct BulkRefusal {
    pub id: MediaId,
    /// `not_found`, `in_use`, `is_share_picture`, `infected` or `too_many_tags`.
    pub problem: &'static str,
}

#[derive(Serialize, ToSchema)]
pub struct BulkResult {
    pub done: Vec<MediaId>,
    pub refused: Vec<BulkRefusal>,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
pub struct ZipQuery {
    /// At most 100 IDs, with commas between them.
    pub ids: String,
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct MediaEvent {
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub at: OffsetDateTime,
    /// Fixed words.
    #[schema(example = "media.replaced")]
    pub action: String,
    /// Empty when the worker did it, or when that account is gone.
    pub who: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct MediaActivity {
    /// The newest 50, the newest first.
    pub events: Vec<MediaEvent>,
}
