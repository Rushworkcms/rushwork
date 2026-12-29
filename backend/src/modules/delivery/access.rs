//! The door for API keys. It knows no cookies, so nothing here can act as a signed-in person.

use axum::{
    extract::{FromRequestParts, Request},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use sqlx::PgPool;
use time::OffsetDateTime;

use crate::{
    App,
    error::Error,
    middleware::{
        client::Client,
        limiter::{HOUR, MINUTE},
    },
    modules::{
        api_keys::{dto::Kind, secret::Key},
        audit::{self, Action},
        content::preview::Token,
        projects::{
            access::ProjectDb,
            ids::{EntryId, EnvironmentId, KeyId, ProjectId},
        },
        websites::{self, dto::EnvironmentKind},
    },
};

/// A key or a preview token that works, and what it may read.
pub struct KeyAccess {
    app: App,
    pub kind: Kind,
    pub drafts: bool,
    /// The one draft that a preview token shows.
    pub preview: Option<EntryId>,
    pub project: ProjectId,
    pub project_name: String,
    pub environment: EnvironmentId,
    pub environment_kind: EnvironmentKind,
}

impl KeyAccess {
    /// The role behind the first pool cannot read a single draft, whatever a query asks for.
    pub async fn db(&self) -> Result<ProjectDb, Error> {
        let pool = if self.drafts || self.preview.is_some() {
            &self.app.database
        } else {
            &self.app.delivery
        };
        ProjectDb::open(pool, self.project).await
    }
}

#[derive(sqlx::FromRow)]
struct Row {
    id: KeyId,
    project_id: ProjectId,
    environment_id: EnvironmentId,
    key_hash: Vec<u8>,
    drafts: bool,
    ends_at: Option<OffsetDateTime>,
    revoked_at: Option<OffsetDateTime>,
    last_used_at: Option<OffsetDateTime>,
    project_name: String,
    project_open: bool,
}

/// Row security shows only the row with this finder.
async fn find(database: &PgPool, key: &Key) -> Result<Option<Row>, Error> {
    let mut db = database.begin().await?;
    sqlx::query("select set_config('rushwork.finder', $1, true)")
        .bind(&key.finder)
        .execute(&mut *db)
        .await?;
    let row = sqlx::query_as(
        "select k.id, k.project_id, k.environment_id, k.key_hash, k.drafts, k.ends_at, k.revoked_at, k.last_used_at, p.name as project_name,
                p.archived_at is null and p.suspended_at is null and p.deleted_at is null as project_open
         from api_keys k join projects p on p.id = k.project_id where k.finder = $1 and k.kind = $2",
    );
    Ok(row
        .bind(&key.finder)
        .bind(key.kind)
        .fetch_optional(&mut *db)
        .await?)
}

enum Sent {
    Key(Key),
    Preview(Token),
}

/// A key in the address is never read, because addresses end up in logs.
fn sent(app: &App, headers: &HeaderMap) -> Option<Sent> {
    let mut values = headers.get_all(header::AUTHORIZATION).iter();
    let text = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    let (scheme, text) = text.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("bearer") {
        return None;
    }
    let text = text.trim();
    if Token::is_one(text) {
        return Token::parse(&app.settings.signing_key, text).map(Sent::Preview);
    }
    Key::parse(text).map(Sent::Key)
}

async fn refuse<T>(app: &App, client: &Client) -> Result<T, Error> {
    app.limit_network("wrong-key", client, 60, MINUTE).await?;
    Err(Error::KeyInvalid)
}

impl FromRequestParts<App> for KeyAccess {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let client = Client::from_request_parts(parts, app).await?;
        let key = match sent(app, &parts.headers) {
            None => return refuse(app, &client).await,
            Some(Sent::Preview(token)) => return preview(parts, app, &client, token).await,
            Some(Sent::Key(key)) => key,
        };
        let Some(row) = find(&app.delivery, &key).await? else {
            return refuse(app, &client).await;
        };
        if !key.matches(&row.key_hash) {
            return refuse(app, &client).await;
        }
        if row.revoked_at.is_some() {
            // The whole key is right, so somebody still has it. Once an hour is enough to see that.
            let who = row.id.0.to_string();
            if app.within("revoked-key", &who, 1, HOUR).await.is_ok() {
                let mut db = ProjectDb::open(&app.database, row.project_id).await?;
                let target = ("key", row.id.0);
                audit::record_in(&mut db, &client, Action::KeyRevokedUsed, None, target).await?;
                db.commit().await?;
            }
            return refuse(app, &client).await;
        }
        let now = OffsetDateTime::now_utc();
        if !row.project_open || row.ends_at.is_some_and(|ends_at| ends_at <= now) {
            return refuse(app, &client).await;
        }
        app.limit("key-use", &row.id.0.to_string(), 600, MINUTE)
            .await?;

        let mut db = ProjectDb::open(&app.delivery, row.project_id).await?;
        let Some(environment_kind) = open_environment(&mut db, row.environment_id).await? else {
            return refuse(app, &client).await;
        };
        check_origin(
            &mut db,
            parts,
            key.kind,
            row.environment_id,
            environment_kind,
        )
        .await?;
        if row
            .last_used_at
            .is_none_or(|at| now - at >= time::Duration::minutes(1))
        {
            sqlx::query(
                "update api_keys set last_used_at = now() where project_id = $1 and id = $2",
            )
            .bind(db.project)
            .bind(row.id)
            .execute(&mut *db)
            .await?;
        }
        db.commit().await?;
        Ok(Self {
            app: app.clone(),
            kind: key.kind,
            drafts: row.drafts,
            preview: None,
            project: row.project_id,
            project_name: row.project_name,
            environment: row.environment_id,
            environment_kind,
        })
    }
}

/// `None` for an archived one.
async fn open_environment(
    db: &mut ProjectDb,
    id: EnvironmentId,
) -> Result<Option<EnvironmentKind>, Error> {
    let kind = sqlx::query_scalar(
        "select kind from environments where project_id = $1 and id = $2 and archived_at is null",
    );
    Ok(kind
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Browsers add an origin. A secret key next to it has leaked into a web page.
async fn check_origin(
    db: &mut ProjectDb,
    parts: &Parts,
    kind: Kind,
    environment: EnvironmentId,
    environment_kind: EnvironmentKind,
) -> Result<(), Error> {
    let Some(origin) = parts.headers.get(header::ORIGIN) else {
        return Ok(());
    };
    if kind == Kind::Secret {
        return Err(Error::BrowserRefused);
    }
    let origin = origin.to_str().map_err(|_| Error::OriginNotAllowed)?;
    if websites::store::is_origin(db, environment, environment_kind, origin).await? {
        return Ok(());
    }
    Err(Error::OriginNotAllowed)
}

/// It works like a public key: from a website of its environment, or from a server.
async fn preview(
    parts: &Parts,
    app: &App,
    client: &Client,
    token: Token,
) -> Result<KeyAccess, Error> {
    app.limit("key-use", &token.entry.0.to_string(), 600, MINUTE)
        .await?;
    let mut db = ProjectDb::open(&app.delivery, token.project).await?;
    let name: Option<String> = sqlx::query_scalar(
        "select name from projects where id = $1 and archived_at is null and suspended_at is null and deleted_at is null",
    )
    .bind(token.project)
    .fetch_optional(&mut *db)
    .await?;
    let environment = open_environment(&mut db, token.environment).await?;
    let (Some(project_name), Some(environment_kind)) = (name, environment) else {
        return refuse(app, client).await;
    };
    check_origin(
        &mut db,
        parts,
        Kind::Public,
        token.environment,
        environment_kind,
    )
    .await?;
    Ok(KeyAccess {
        app: app.clone(),
        kind: Kind::Public,
        drafts: false,
        preview: Some(token.entry),
        project: token.project,
        project_name,
        environment: token.environment,
        environment_kind,
    })
}

/// Lets a page read the answer only if the door let its origin in. Cookies are never allowed,
/// so the question before the real one can be answered the same for everybody.
pub async fn cors(request: Request, next: Next) -> Response {
    let origin = request.headers().get(header::ORIGIN).cloned();
    let mut response = if request.method() == Method::OPTIONS {
        let mut answer = StatusCode::NO_CONTENT.into_response();
        let headers = answer.headers_mut();
        for (name, value) in [
            (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
            (header::ACCESS_CONTROL_ALLOW_METHODS, "GET"),
            (
                header::ACCESS_CONTROL_ALLOW_HEADERS,
                "authorization, if-none-match",
            ),
            (header::ACCESS_CONTROL_MAX_AGE, "600"),
        ] {
            headers.insert(name, HeaderValue::from_static(value));
        }
        answer
    } else {
        let mut response = next.run(request).await;
        // Every refusal of an origin or of a secret key in a browser stays unreadable for the page.
        let refused = matches!(
            response.extensions().get::<Error>(),
            Some(Error::OriginNotAllowed | Error::BrowserRefused)
        );
        if let (Some(origin), false) = (origin, refused) {
            response
                .headers_mut()
                .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
        }
        response
    };
    response
        .headers_mut()
        .append(header::VARY, HeaderValue::from_static("Origin"));
    response
}
