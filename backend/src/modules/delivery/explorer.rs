//! The pass of the explorer in the Studio. It reads published content like a key does, so nobody has to paste a key.
//! It belongs to one session. Every use asks again whether that person may still read the project.

use axum::{Json, extract::State, http::StatusCode};
use time::{Duration, OffsetDateTime};

use super::dto::{ExplorerPass, StartExplorer};
use crate::{
    App,
    config::Key,
    error::{Error, ErrorBody},
    middleware::limiter::HOUR,
    modules::{
        auth::domain::ids::SessionId,
        projects::{
            access::ProjectAccess,
            ids::{EnvironmentId, ProjectId},
            permission::Permission,
        },
        websites::handlers::open_environment,
    },
    signed::{self, Sort},
};

const SORT: Sort = Sort {
    start: "rw_exp_",
    purpose: "explorer",
};
const LIFE: Duration = Duration::minutes(10);

pub struct Pass {
    pub project: ProjectId,
    pub environment: EnvironmentId,
    pub session: SessionId,
}

impl Pass {
    fn text(&self, key: &Key, ends_at: OffsetDateTime) -> String {
        let ids = [self.project.0, self.environment.0, self.session.0];
        signed::text(key, &SORT, ids, ends_at)
    }

    pub fn is_one(text: &str) -> bool {
        text.starts_with(SORT.start)
    }

    pub fn parse(key: &Key, text: &str) -> Option<Self> {
        let ([project, environment, session], _) = signed::parse(key, &SORT, text)?;
        Some(Self {
            project: ProjectId(project),
            environment: EnvironmentId(environment),
            session: SessionId(session),
        })
    }
}

/// Get a pass for the explorer. It reads published content of one environment for 10 minutes, and only from the Studio.
///
/// Needs `content.read`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/explorer/pass", tag = "API keys", params(("project" = String, Path)), request_body = StartExplorer, responses(
    (status = 201, body = ExplorerPass),
    (status = 403, body = ErrorBody, description = "`permission_denied`, also for every app"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn pass(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<StartExplorer>,
) -> Result<(StatusCode, Json<ExplorerPass>), Error> {
    // A key and a pass read nothing in an archived project either.
    access.may_change(Permission::ContentRead).await?;
    // An app has a token of its own and no session that a pass could end with.
    if access.person.is_program() {
        return Err(Error::PermissionDenied);
    }
    app.limit("explorer", &access.user().0.to_string(), 30, HOUR)
        .await?;
    let mut db = access.db_to_change().await?;
    let environment = open_environment(&mut db, input.environment).await?;
    let pass = Pass {
        project: db.project,
        environment,
        session: access.person.session,
    };
    let ends_at = OffsetDateTime::now_utc() + LIFE;
    let answer = ExplorerPass {
        pass: pass.text(&app.settings.signing_key, ends_at),
        ends_at,
    };
    Ok((StatusCode::CREATED, Json(answer)))
}
