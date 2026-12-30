use axum::{
    Json,
    extract::{Query, State},
    http::StatusCode,
};
use url::Url;

use super::{
    dto::{MessageState, Messages, MessagesQuery, NewSecret, SaveWebhook, Webhook, Webhooks},
    signature::Secret,
    store::{self, Values},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    form::Form,
    middleware::limiter::{DAY, MINUTE},
    modules::{
        audit::Action,
        auth::domain::{fields, token::fill_random},
        projects::{
            access::{Id, ProjectAccess, ProjectDb},
            ids::{MessageId, WebhookId},
            permission::Permission,
        },
        websites::handlers::open_environment,
    },
};

/// The webhooks of a project.
///
/// Needs `webhooks.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/webhooks", tag = "Webhooks", params(("project" = String, Path)), responses(
    (status = 200, body = Webhooks),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn list(access: ProjectAccess) -> Result<Json<Webhooks>, Error> {
    access.may(Permission::WebhooksManage).await?;
    let mut db = access.db().await?;
    let webhooks = store::list(&mut db, None).await?;
    Ok(Json(Webhooks { webhooks }))
}

/// One webhook.
///
/// Needs `webhooks.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/webhooks/{webhook_id}", tag = "Webhooks", params(("project" = String, Path), ("webhook_id" = WebhookId, Path)), responses(
    (status = 200, body = Webhook),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn read(access: ProjectAccess, Id(id): Id<WebhookId>) -> Result<Json<Webhook>, Error> {
    access.may(Permission::WebhooksManage).await?;
    let mut db = access.db().await?;
    Ok(Json(store::one(&mut db, id).await?))
}

/// The address is checked again before each message, because a name can lead somewhere else by then.
fn address(app: &App, text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Err("required");
    }
    if text.len() > 2000 {
        return Err("too_long");
    }
    let url = Url::parse(text).map_err(|_| "invalid_url")?;
    let scheme = match url.scheme() {
        "https" => true,
        "http" => !app.settings.webhook_networks.is_empty(),
        _ => false,
    };
    if !scheme {
        return Err("only_https");
    }
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return Err("invalid_url");
    }
    url.host_str().map(|_| url.to_string()).ok_or("invalid_url")
}

struct Read {
    name: String,
    url: String,
    events: Vec<&'static str>,
}

fn check(app: &App, input: &SaveWebhook) -> Result<Read, Error> {
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let url = form.read("url", address(app, &input.url));
    let events: Vec<_> = input.events.iter().map(|event| event.name()).collect();
    let events = if events.is_empty() {
        Err("required")
    } else {
        Ok(events)
    };
    let events = form.read("events", events);
    match (name, url, events) {
        (Some(name), Some(url), Some(events)) => Ok(Read { name, url, events }),
        _ => Err(form.refuse()),
    }
}

fn salt() -> Result<[u8; 32], Error> {
    let mut salt = [0; 32];
    fill_random(&mut salt)?;
    Ok(salt)
}

async fn with_secret(
    app: &App,
    db: &mut ProjectDb,
    id: WebhookId,
    salt: &[u8],
) -> Result<Json<NewSecret>, Error> {
    Ok(Json(NewSecret {
        webhook: store::one(db, id).await?,
        secret: Secret::of(&app.settings.signing_key, db.project, id, salt).text(),
    }))
}

/// Add a webhook. The answer shows its signing secret once.
///
/// Needs `webhooks.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/webhooks", tag = "Webhooks", params(("project" = String, Path)), request_body = SaveWebhook, responses(
    (status = 201, body = NewSecret),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: the last check is over 10 minutes old"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`too_many`, `environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn add(
    State(app): State<App>,
    access: ProjectAccess,
    Json(input): Json<SaveWebhook>,
) -> Result<(StatusCode, Json<NewSecret>), Error> {
    access.may_change(Permission::WebhooksManage).await?;
    let read = check(&app, &input)?;
    access.person.checked()?;
    app.limit("webhook", &access.project.id.0.to_string(), 40, DAY)
        .await?;
    let salt = salt()?;
    let mut db = access.db_to_count().await?;
    let environment = open_environment(&mut db, input.environment).await?;
    let values = Values {
        name: &read.name,
        url: &read.url,
        environment,
        events: read.events,
        on: input.on,
    };
    let id = store::add(&mut db, values, &salt, access.user()).await?;
    let id = id.ok_or(Error::Conflict(
        "too_many",
        "A project can have at most 20 webhooks.",
    ))?;
    access
        .record(&mut db, Action::WebhookAdded, ("webhook", id.0))
        .await?;
    let answer = with_secret(&app, &mut db, id, &salt).await?;
    db.commit().await?;
    Ok((StatusCode::CREATED, answer))
}

/// Change a webhook, or switch it on or off. The secret stays.
///
/// Needs `webhooks.manage`.
#[utoipa::path(patch, path = "/api/v1/projects/{project}/webhooks/{webhook_id}", tag = "Webhooks", params(("project" = String, Path), ("webhook_id" = WebhookId, Path)), request_body = SaveWebhook, responses(
    (status = 200, body = Webhook),
    (status = 403, body = ErrorBody, description = "`permission_denied`, or `step_up_required`: only when the address changes"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`environment_archived` or `project_archived`"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`")
))]
pub async fn change(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<WebhookId>,
    Json(input): Json<SaveWebhook>,
) -> Result<Json<Webhook>, Error> {
    access.may_change(Permission::WebhooksManage).await?;
    let mut db = access.db_to_change().await?;
    let before = store::one(&mut db, id).await?;
    let read = check(&app, &input)?;
    // Messages would go to somebody else from now on.
    if read.url != before.url {
        access.person.checked()?;
    }
    let values = Values {
        name: &read.name,
        url: &read.url,
        environment: open_environment(&mut db, input.environment).await?,
        events: read.events,
        on: input.on,
    };
    store::change(&mut db, id, values).await?;
    access
        .record(&mut db, Action::WebhookChanged, ("webhook", id.0))
        .await?;
    let webhook = store::one(&mut db, id).await?;
    db.commit().await?;
    Ok(Json(webhook))
}

/// Make a new secret. For one day, messages carry a signature with each of the two.
///
/// Needs `webhooks.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/webhooks/{webhook_id}/new-secret", tag = "Webhooks", params(("project" = String, Path), ("webhook_id" = WebhookId, Path)), responses(
    (status = 200, body = NewSecret),
    (status = 403, body = ErrorBody, description = "`permission_denied` or `step_up_required`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn new_secret(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<WebhookId>,
) -> Result<Json<NewSecret>, Error> {
    access.may_change(Permission::WebhooksManage).await?;
    access.person.checked()?;
    app.limit("webhook", &access.project.id.0.to_string(), 40, DAY)
        .await?;
    let salt = salt()?;
    let mut db = access.db_to_change().await?;
    store::one(&mut db, id).await?;
    store::renew(&mut db, id, &salt).await?;
    access
        .record(&mut db, Action::WebhookSecretRenewed, ("webhook", id.0))
        .await?;
    let answer = with_secret(&app, &mut db, id, &salt).await?;
    db.commit().await?;
    Ok(answer)
}

/// Delete a webhook and the messages that still wait.
///
/// Needs `webhooks.manage`.
#[utoipa::path(delete, path = "/api/v1/projects/{project}/webhooks/{webhook_id}", tag = "Webhooks", params(("project" = String, Path), ("webhook_id" = WebhookId, Path)), responses(
    (status = 204, description = "Deleted"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`project_archived`")
))]
pub async fn delete(access: ProjectAccess, Id(id): Id<WebhookId>) -> Result<StatusCode, Error> {
    access.may_change(Permission::WebhooksManage).await?;
    let mut db = access.db_to_change().await?;
    if !store::delete(&mut db, id).await? {
        return Err(Error::NotFound);
    }
    access
        .record(&mut db, Action::WebhookDeleted, ("webhook", id.0))
        .await?;
    db.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

fn is_off() -> Error {
    Error::Conflict("webhook_off", "This webhook is off. Switch it on first.")
}

/// Send a test message.
///
/// Needs `webhooks.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/webhooks/{webhook_id}/test", tag = "Webhooks", params(("project" = String, Path), ("webhook_id" = WebhookId, Path)), responses(
    (status = 202, description = "It waits to be sent"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`webhook_off` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn test(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<WebhookId>,
) -> Result<StatusCode, Error> {
    access.may_change(Permission::WebhooksManage).await?;
    app.limit("webhook-test", &access.project.id.0.to_string(), 10, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    if store::one(&mut db, id).await?.off.is_some() {
        return Err(is_off());
    }
    store::test(&mut db, id).await?;
    db.commit().await?;
    Ok(StatusCode::ACCEPTED)
}

/// What was sent in the last 7 days, newest first, 50 for each page.
///
/// Needs `webhooks.manage`.
#[utoipa::path(get, path = "/api/v1/projects/{project}/webhooks/{webhook_id}/messages", tag = "Webhooks", params(("project" = String, Path), ("webhook_id" = WebhookId, Path), MessagesQuery), responses(
    (status = 200, body = Messages),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody)
))]
pub async fn messages(
    access: ProjectAccess,
    Id(id): Id<WebhookId>,
    Query(query): Query<MessagesQuery>,
) -> Result<Json<Messages>, Error> {
    access.may(Permission::WebhooksManage).await?;
    let mut db = access.db().await?;
    store::one(&mut db, id).await?;
    let (messages, more) = store::messages(&mut db, id, query.before).await?;
    Ok(Json(Messages { messages, more }))
}

/// Send one message again, with the same ID and the same body.
///
/// Needs `webhooks.manage`.
#[utoipa::path(post, path = "/api/v1/projects/{project}/webhook-messages/{message_id}/again", tag = "Webhooks", params(("project" = String, Path), ("message_id" = MessageId, Path)), responses(
    (status = 202, description = "It waits to be sent"),
    (status = 403, body = ErrorBody, description = "`permission_denied`"),
    (status = 404, body = ErrorBody),
    (status = 409, body = ErrorBody, description = "`webhook_off` or `project_archived`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn again(
    State(app): State<App>,
    access: ProjectAccess,
    Id(id): Id<MessageId>,
) -> Result<StatusCode, Error> {
    access.may_change(Permission::WebhooksManage).await?;
    app.limit("webhook-test", &access.project.id.0.to_string(), 10, MINUTE)
        .await?;
    let mut db = access.db_to_change().await?;
    match store::message(&mut db, id).await? {
        None => return Err(Error::NotFound),
        Some((_, false)) => return Err(is_off()),
        Some((MessageState::Waiting, true)) => {}
        Some(_) => store::again(&mut db, id).await?,
    }
    db.commit().await?;
    Ok(StatusCode::ACCEPTED)
}
