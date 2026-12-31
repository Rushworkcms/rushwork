use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};

use crate::modules::{
    content::dto::{ContentType, TypeKind},
    projects::ids::{EntryId, EnvironmentId, ReleaseId, TypeId},
    websites::dto::EnvironmentKind,
};

/// As many as one release can move.
pub const MOST_ENTRIES: usize = 1000;

#[derive(Clone, Copy)]
pub struct Side {
    pub id: EnvironmentId,
    pub kind: EnvironmentKind,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct CompareWith {
    /// The environment that things would come from.
    #[param(inline)]
    pub from: EnvironmentKind,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckRelease {
    pub from: EnvironmentKind,
    /// IDs of content types and components.
    #[serde(default)]
    pub types: Vec<TypeId>,
    /// At most 1000. Each goes in every language that is published there.
    #[serde(default)]
    pub entries: Vec<EntryId>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct StartRelease {
    /// Made by you. Sending the same one again starts nothing new.
    pub id: ReleaseId,
    pub from: EnvironmentKind,
    /// The same as for the summary.
    #[serde(default)]
    pub types: Vec<TypeId>,
    /// The same as for the summary.
    #[serde(default)]
    pub entries: Vec<EntryId>,
    /// From the summary that you agreed to.
    pub seen: String,
}

#[derive(Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub struct ReleasesQuery {
    /// The number of the last release that you have.
    #[serde(default)]
    pub before: Option<i32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Difference {
    New,
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum FieldChange {
    New,
    /// It was retired there, and comes back.
    Restored,
    /// Websites stop getting it.
    Retired,
    /// The other environment does not know it, so websites stop getting it too.
    Gone,
    /// The same field with other rules.
    Changed,
    /// Websites get it under another key.
    Renamed,
    /// Its values are of another kind.
    KindChanged,
}

#[derive(Debug, PartialEq, Serialize, ToSchema)]
pub struct ChangedField {
    #[schema(example = "Summary")]
    pub name: String,
    pub change: FieldChange,
    pub required: bool,
    /// Only in a summary, for a field that websites stop getting: how many published entries have a value for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub filled_in: Option<i64>,
    /// Only for `renamed`: the key that websites ask for until then.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "title")]
    pub old_key: Option<String>,
    /// Only for `renamed`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "headline")]
    pub new_key: Option<String>,
    /// Where published entries there have its value.
    #[serde(skip)]
    pub slots: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct TypeDifference {
    pub id: TypeId,
    #[schema(example = "article")]
    pub key: String,
    #[schema(example = "Article")]
    pub name: String,
    pub kind: TypeKind,
    pub state: Difference,
    /// Without retired ones.
    pub fields: usize,
    /// Empty for a new type.
    pub changes: Vec<ChangedField>,
}

#[derive(Clone, Serialize, Deserialize, ToSchema)]
pub struct MovedLanguage {
    #[schema(example = "en")]
    pub language: String,
    pub number: i32,
    /// The version that websites get until then.
    pub before: Option<i32>,
    /// Only in a summary, and only when the type needs a review.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct EntryDifference {
    pub id: EntryId,
    pub title: Option<String>,
    /// The key of its content type.
    pub r#type: String,
    pub state: Difference,
    pub languages: Vec<MovedLanguage>,
    /// Where it comes from.
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub published_at: OffsetDateTime,
    /// Keys of the types in this answer that it uses.
    pub needs: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Differences {
    pub types: Vec<TypeDifference>,
    /// How many types are the same in both.
    pub same_types: usize,
    /// Those that were published last, at most 1000.
    pub entries: Vec<EntryDifference>,
    pub more: bool,
    pub same_entries: i64,
    /// How many are published only in the environment that would get the release. They stay.
    pub only_there: i64,
}

/// One reason why a release cannot run.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct ReleaseProblem {
    /// A fixed word, such as `review_needed`, `link_missing`, `taken_live` or `types_not_released`.
    #[schema(example = "link_missing")]
    pub problem: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<EntryId>,
    /// Added when it is read, and never saved with the release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<i32>,
    /// The place in the document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The key of a type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#type: Option<String>,
    /// The entry that it links to, or that has the address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other: Option<EntryId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_title: Option<String>,
    /// The key of the component that is missing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_type: Option<String>,
    /// Whether adding what is missing to the release would solve it.
    #[serde(default)]
    pub can_add: bool,
}

#[derive(Serialize, ToSchema)]
pub struct Summary {
    /// Empty when the release can start. All of them at once, but at most 200.
    pub problems: Vec<ReleaseProblem>,
    /// Send it when you start the release. Missing while there are problems.
    pub seen: Option<String>,
    pub types: Vec<TypeDifference>,
    pub entries: Vec<EntryDifference>,
    /// How many are published only in the environment that gets the release. They stay.
    pub only_there: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ReleaseState {
    Waiting,
    Running,
    Finished,
    /// Nothing was changed.
    Failed,
}

impl ReleaseState {
    pub const fn is_over(self) -> bool {
        matches!(self, Self::Finished | Self::Failed)
    }
}

#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct ReleaseRow {
    pub id: ReleaseId,
    /// Counts up in each project.
    pub number: i32,
    pub from: EnvironmentKind,
    pub to: EnvironmentKind,
    pub state: ReleaseState,
    pub types: i32,
    pub entries: i32,
    /// How many entries are checked so far.
    pub done: i32,
    pub started_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub started_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub finished_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct Releases {
    pub releases: Vec<ReleaseRow>,
    pub more: bool,
}

#[derive(Serialize, ToSchema)]
pub struct MovedEntry {
    pub id: EntryId,
    pub title: Option<String>,
    pub r#type: String,
    pub language: String,
    pub number: i32,
}

#[derive(Serialize, ToSchema)]
pub struct Release {
    #[serde(flatten)]
    pub release: ReleaseRow,
    /// Why it failed.
    pub problems: Vec<ReleaseProblem>,
    pub moved_types: Vec<TypeDifference>,
    /// In exactly these versions. Without those that were erased since.
    pub moved_entries: Vec<MovedEntry>,
}

/// One entry in one language, on its way.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, sqlx::FromRow)]
pub struct Moving {
    pub entry: uuid::Uuid,
    pub language: String,
    pub number: i32,
    /// The version that websites of the target get until then.
    pub before: Option<i32>,
    #[serde(skip)]
    pub type_id: uuid::Uuid,
    /// Where it comes from.
    #[serde(skip)]
    pub published_at: OffsetDateTime,
}

pub struct Work {
    pub from: Side,
    pub to: Side,
    pub types: Vec<ContentType>,
    /// In the order of the entries, so that two releases lock them in the same order.
    pub entries: Vec<Moving>,
}
