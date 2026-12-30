//! The door for API keys. It knows no cookies, so nothing here can act as a signed-in person.

use axum::{
    extract::{FromRequestParts, Request},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use ipnet::IpNet;
use sqlx::PgPool;
use time::OffsetDateTime;

use super::explorer::Pass;
use crate::{
    App,
    error::Error,
    middleware::{
        client::Client,
        limiter::{HOUR, MINUTE},
    },
    modules::{
        api_keys::{dto::Kind, networks, secret::Key},
        audit::{self, Action},
        auth::handlers::Current,
        content::preview::Token,
        projects::{
            access::{Member, ProjectDb, State},
            ids::{EntryId, EnvironmentId, KeyId, ProjectId},
            permission::Permission,
        },
        usage,
        websites::{self, dto::EnvironmentKind},
    },
};

/// A key, a preview token or a pass of the explorer that works, and what it may read.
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
    per_minute: i32,
    networks: Vec<IpNet>,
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
        "select k.id, k.project_id, k.environment_id, k.key_hash, k.drafts, k.per_minute, k.networks, k.ends_at, k.revoked_at, k.last_used_at, p.name as project_name,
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
    Pass(Pass),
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
    if Pass::is_one(text) {
        return Pass::parse(&app.settings.signing_key, text).map(Sent::Pass);
    }
    Key::parse(text).map(Sent::Key)
}

async fn refuse<T>(app: &App, client: &Client) -> Result<T, Error> {
    app.limit_network("wrong-key", client, 60, MINUTE).await?;
    Err(Error::KeyInvalid)
}

/// Tells the project what happened to its key. Once an hour is enough to see it.
async fn tell(
    app: &App,
    client: &Client,
    row: &Row,
    name: &'static str,
    action: Action,
) -> Result<(), Error> {
    if app
        .within(name, &row.id.0.to_string(), 1, HOUR)
        .await
        .is_ok()
    {
        let mut db = ProjectDb::open(&app.database, row.project_id).await?;
        audit::record_in(&mut db, client, action, None, ("key", row.id.0)).await?;
        db.commit().await?;
    }
    Ok(())
}

impl FromRequestParts<App> for KeyAccess {
    type Rejection = Error;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Error> {
        let client = Client::from_request_parts(parts, app).await?;
        let key = match sent(app, &parts.headers) {
            None => return refuse(app, &client).await,
            Some(Sent::Preview(token)) => return preview(parts, app, &client, token).await,
            Some(Sent::Pass(pass)) => return explorer(parts, app, client, pass).await,
            Some(Sent::Key(key)) => key,
        };
        let Some(row) = find(&app.delivery, &key).await? else {
            return refuse(app, &client).await;
        };
        if !key.matches(&row.key_hash) {
            return refuse(app, &client).await;
        }
        if row.revoked_at.is_some() {
            // The whole key is right, so somebody still has it.
            tell(app, &client, &row, "revoked-key", Action::KeyRevokedUsed).await?;
            return refuse(app, &client).await;
        }
        let now = OffsetDateTime::now_utc();
        if !row.project_open || row.ends_at.is_some_and(|ends_at| ends_at <= now) {
            return refuse(app, &client).await;
        }
        // Before the limit, so a thief far away cannot use up the requests of the real owner.
        if !networks::allow(&row.networks, client.address) {
            tell(app, &client, &row, "key-address", Action::KeyAddressRefused).await?;
            app.limit_network("wrong-key", &client, 60, MINUTE).await?;
            return Err(Error::AddressNotAllowed);
        }
        let most = u32::try_from(row.per_minute).map_err(|_| Error::Internal)?;
        app.limit("key-use", &row.id.0.to_string(), most, MINUTE)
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
        count(app, db).await?;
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

/// The last step of every door. All keys of a project, its previews and its explorer count together,
/// so that one project cannot slow down the others.
async fn count(app: &App, mut db: ProjectDb) -> Result<(), Error> {
    let (project, own) = (db.project, usage::store::per_minute(&mut db).await?);
    db.commit().await?;
    app.count_request(project, own).await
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
    count(app, db).await?;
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

/// Only for a page of the Studio itself, and only as long as its person is signed in and may read here.
async fn explorer(
    parts: &Parts,
    app: &App,
    client: Client,
    pass: Pass,
) -> Result<KeyAccess, Error> {
    let header = |name: &str| parts.headers.get(name).map(HeaderValue::as_bytes);
    let own = app.settings.public_url.origin().ascii_serialization();
    // Browsers leave the origin out when a page reads from its own website, and say so in the second one.
    if header("origin").is_some_and(|origin| origin != own.as_bytes())
        || header("sec-fetch-site").is_some_and(|site| site != b"same-origin")
    {
        return Err(Error::OriginNotAllowed);
    }
    app.limit("explorer-use", &pass.session.0.to_string(), 60, MINUTE)
        .await?;
    let Some(person) = Current::again(app, pass.session).await? else {
        return refuse(app, &client).await;
    };
    let member = Member::again(app, client.clone(), person, pass.project).await;
    let member = match member.and_then(Member::enter) {
        Ok(member) if member.has(Permission::ContentRead) => member,
        Err(error @ (Error::Internal | Error::Unavailable)) => return Err(error),
        _ => return refuse(app, &client).await,
    };
    let mut db = ProjectDb::open(&app.delivery, pass.project).await?;
    let environment = open_environment(&mut db, pass.environment).await?;
    let (State::Active, Some(environment_kind)) = (member.project.state(), environment) else {
        return refuse(app, &client).await;
    };
    count(app, db).await?;
    Ok(KeyAccess {
        app: app.clone(),
        kind: Kind::Public,
        drafts: false,
        preview: None,
        project: pass.project,
        project_name: member.project.name.clone(),
        environment: pass.environment,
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
            Some(Error::OriginNotAllowed | Error::BrowserRefused | Error::AddressNotAllowed)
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
