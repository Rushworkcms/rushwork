use serde::Serialize;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::modules::{
    projects::ids::{EntryId, FieldId, JobId},
    websites::dto::EnvironmentKind,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum JobKind {
    /// Gives entries without a value the start value of a field.
    Fill,
    /// Takes values that became private out of the copies that websites read.
    Clean,
    /// Prepares filtering and sorting by a field for websites.
    Filter,
    /// Looks for entries with the same value, and starts the rule that no two may have it.
    Unique,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum JobState {
    Waiting,
    Running,
    Finished,
    Failed,
    Stopped,
}

impl JobState {
    pub const fn is_open(self) -> bool {
        matches!(self, Self::Waiting | Self::Running)
    }
}

/// Work in the background after a type was published. One at a time for each type.
#[derive(Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct TypeJob {
    pub id: JobId,
    pub kind: JobKind,
    /// The version of the type that it belongs to.
    pub version: i32,
    /// The field that is filled, or that it prepares.
    pub field_id: Option<FieldId>,
    /// Whose copies are cleaned, or where the field can be found by its values then.
    pub environment: Option<EnvironmentKind>,
    pub state: JobState,
    /// How many entries it is about. 0 until it starts.
    pub total: i32,
    pub done: i32,
    /// Entries that could not be saved, because other values in them no longer fit.
    pub skipped: i32,
    /// Why it stopped or failed.
    #[schema(example = "newer_version")]
    pub problem: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub ended_at: Option<OffsetDateTime>,
    /// The person or app that stopped it.
    pub stopped_by: Option<String>,
    #[serde(skip)]
    pub found: Vec<Uuid>,
    /// Up to 20 entries that share a value with another one, so that the rule could not start. Empty for whoever may not
    /// read content.
    #[sqlx(skip)]
    pub entries: Vec<SameEntry>,
}

#[derive(Clone, Serialize, ToSchema, sqlx::FromRow)]
pub struct SameEntry {
    pub id: EntryId,
    pub title: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct TypeJobs {
    /// The newest 50, newest first.
    pub jobs: Vec<TypeJob>,
}
