use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;

use crate::modules::{
    projects::{ids::AppId, permission::Permission},
    websites::dto::EnvironmentKind,
};

#[derive(Serialize, ToSchema)]
pub struct Program {
    pub id: AppId,
    #[schema(example = "Translation service")]
    pub name: String,
    pub description: String,
    pub permissions: BTreeSet<Permission>,
    /// Where it may publish, if it has `content.publish`.
    pub environments: BTreeSet<EnvironmentKind>,
    /// The start of its token, to recognize it.
    #[schema(example = "rw_app_4Tz9QbLm...")]
    pub token_start: String,
    /// Who made the token that works now.
    pub created_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub created_at: OffsetDateTime,
    /// To the hour.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub last_used_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct Programs {
    pub apps: Vec<Program>,
    /// What you can give to an app: what fits one, and what you have yourself.
    pub may_have: BTreeSet<Permission>,
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct SaveProgram {
    #[schema(example = "Translation service")]
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub permissions: BTreeSet<Permission>,
    /// Where it may publish. Missing for a new app means development only, and later that nothing changes.
    pub environments: Option<BTreeSet<EnvironmentKind>>,
}

#[derive(Serialize, ToSchema)]
pub struct NewProgram {
    pub app: Program,
    /// Shown only now. Send it as `Authorization: Bearer`.
    pub token: String,
}
