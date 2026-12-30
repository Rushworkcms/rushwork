use serde::{Deserialize, Deserializer, Serialize};
use utoipa::ToSchema;

#[derive(Serialize, ToSchema)]
pub struct Count {
    #[schema(example = 3)]
    pub used: i64,
    #[schema(example = 20)]
    pub most: i32,
}

#[derive(Serialize, ToSchema)]
pub struct Storage {
    /// Files, the smaller copies of pictures, and uploads that have begun, in bytes.
    #[schema(example = 1_288_490_189_i64)]
    pub used: i64,
    /// In bytes. Missing when there is no limit.
    pub most: Option<i64>,
}

#[derive(Serialize, ToSchema)]
pub struct Requests {
    /// The busiest minute of the last 30 days. Approximate: it is saved every 30 seconds.
    #[schema(example = 410)]
    pub busiest_minute: i32,
    /// All of them in the last 30 days. Approximate too.
    #[schema(example = 184_000)]
    pub last_30_days: i64,
    /// For all keys together, in a minute.
    #[schema(example = 6000)]
    pub most: i32,
}

#[derive(Serialize, ToSchema)]
#[schema(as = ProjectUsage)]
pub struct Usage {
    /// Verified or not.
    pub websites: Count,
    /// Those that work.
    pub keys: Count,
    pub storage: Storage,
    pub requests: Requests,
    /// Checks, messages and releases that run at this moment.
    pub jobs: Count,
}

/// A missing number is a mistake and never means "the value of the server".
fn number_or_null<'de, D: Deserializer<'de>>(value: D) -> Result<Option<i32>, D::Error> {
    Option::deserialize(value)
}

/// All five together. `null` uses the value of the server.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(as = OwnLimits)]
pub struct Own {
    #[serde(deserialize_with = "number_or_null")]
    #[schema(required, minimum = 1, maximum = 500)]
    pub websites: Option<i32>,
    #[serde(deserialize_with = "number_or_null")]
    #[schema(required, minimum = 1, maximum = 500)]
    pub keys: Option<i32>,
    /// 1 GB is 1024 MB.
    #[serde(deserialize_with = "number_or_null")]
    #[schema(required, minimum = 1, maximum = 1_000_000)]
    pub storage_gb: Option<i32>,
    /// Requests of all keys together, in a minute.
    #[serde(deserialize_with = "number_or_null")]
    #[schema(required, minimum = 1, maximum = 1_000_000)]
    pub per_minute: Option<i32>,
    /// Checks, messages and releases at the same time.
    #[serde(deserialize_with = "number_or_null")]
    #[schema(required, minimum = 1, maximum = 100)]
    pub jobs: Option<i32>,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectLimits {
    #[schema(example = "example-site-k7m2")]
    pub slug: String,
    #[schema(example = "Example site")]
    pub name: String,
    pub usage: Usage,
    /// What you chose for this project.
    pub own: Own,
    /// What counts where nothing is chosen.
    pub server: Own,
}
