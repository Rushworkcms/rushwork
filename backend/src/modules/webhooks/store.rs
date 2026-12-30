use serde::Serialize;
use serde_json::json;
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use uuid::Uuid;

use super::dto::{Event, Message, MessageState, Off, TEST, Trouble, Webhook};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EntryId, EnvironmentId, MessageId, WebhookId},
        },
        websites::dto::EnvironmentKind,
    },
    workers::outbox::{self, Task},
};

pub const MOST: i64 = 20;
pub const PER_PAGE: usize = 50;

pub async fn list(db: &mut ProjectDb, id: Option<WebhookId>) -> Result<Vec<Webhook>, Error> {
    let webhooks = sqlx::query_as(
        "select w.id, w.name, w.url, e.kind as environment, w.events, w.off, w.worked_at, w.created_at, u.name as created_by
         from webhooks w join environments e on e.project_id = w.project_id and e.id = w.environment_id
         left join users u on u.id = w.created_by
         where w.project_id = $1 and ($2::uuid is null or w.id = $2) order by lower(w.name), w.id",
    );
    Ok(webhooks
        .bind(db.project)
        .bind(id)
        .fetch_all(&mut **db)
        .await?)
}

pub async fn one(db: &mut ProjectDb, id: WebhookId) -> Result<Webhook, Error> {
    let found = list(db, Some(id)).await?.into_iter().next();
    found.ok_or(Error::NotFound)
}

pub struct Values<'a> {
    pub name: &'a str,
    pub url: &'a str,
    pub environment: EnvironmentId,
    pub events: Vec<&'static str>,
    pub on: bool,
}

/// `None` when the project has the most it can have.
pub async fn add(
    db: &mut ProjectDb,
    values: Values<'_>,
    salt: &[u8],
    by: UserId,
) -> Result<Option<WebhookId>, Error> {
    let id = WebhookId::new();
    let made = sqlx::query(
        "insert into webhooks (project_id, id, environment_id, name, url, events, salt, off, created_by)
         select $1, $2, $3, $4, $5, $6, $7, case when not $8 then 'person' end, $9
         where (select count(*) from webhooks where project_id = $1) < $10",
    )
    .bind(db.project)
    .bind(id)
    .bind(values.environment)
    .bind(values.name)
    .bind(values.url)
    .bind(values.events)
    .bind(salt)
    .bind(values.on)
    .bind(by)
    .bind(MOST)
    .execute(&mut **db)
    .await?;
    Ok((made.rows_affected() == 1).then_some(id))
}

/// Keeps the reason when it was off and stays off.
pub async fn change(db: &mut ProjectDb, id: WebhookId, values: Values<'_>) -> Result<(), Error> {
    sqlx::query(
        "update webhooks set environment_id = $3, name = $4, url = $5, events = $6,
                off = case when $7 then null else coalesce(off, 'person') end
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(values.environment)
    .bind(values.name)
    .bind(values.url)
    .bind(values.events)
    .bind(values.on)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// The old secret signs for one more day.
pub async fn renew(db: &mut ProjectDb, id: WebhookId, salt: &[u8]) -> Result<(), Error> {
    sqlx::query(
        "update webhooks set old_salt = salt, old_ends_at = now() + interval '1 day', salt = $3 where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(salt)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn delete(db: &mut ProjectDb, id: WebhookId) -> Result<bool, Error> {
    let gone = sqlx::query("delete from webhooks where project_id = $1 and id = $2");
    let gone = gone.bind(db.project).bind(id).execute(&mut **db).await?;
    Ok(gone.rows_affected() == 1)
}

pub async fn messages(
    db: &mut ProjectDb,
    id: WebhookId,
    before: Option<Uuid>,
) -> Result<(Vec<Message>, bool), Error> {
    let messages = sqlx::query_as(
        "select id, event, created_at, state, tries, tried_at, status, problem, body from webhook_messages
         where project_id = $1 and webhook_id = $2 and ($3::uuid is null or id < $3) order by id desc limit $4",
    );
    let mut messages: Vec<Message> = messages
        .bind(db.project)
        .bind(id)
        .bind(before)
        .bind(i64::try_from(PER_PAGE + 1).unwrap_or(i64::MAX))
        .fetch_all(&mut **db)
        .await?;
    let more = messages.len() > PER_PAGE;
    messages.truncate(PER_PAGE);
    Ok((messages, more))
}

/// What a message says about an entry. Never a title or a value.
#[derive(Default, Serialize)]
pub struct Data<'a> {
    pub entry: Option<EntryId>,
    #[serde(rename = "type")]
    pub of: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub number: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub environment: Option<EnvironmentKind>,
    /// The address on the website, so that this one page can be made again.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slug: Option<&'a str>,
    /// Where it was until now, when that changed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_slug: Option<&'a str>,
    /// `approved` or `changes_wanted`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<&'static str>,
}

/// Call it with the transaction of the change itself, so nothing is told that did not happen.
pub async fn tell(db: &mut ProjectDb, event: Event, data: Data<'_>) -> Result<(), Error> {
    let listening: Vec<WebhookId> = sqlx::query_scalar(
        "select w.id from webhooks w join environments e on e.project_id = w.project_id and e.id = w.environment_id
         where w.project_id = $1 and w.off is null and e.archived_at is null and $2 = any(w.events)
         and ($3::text is null or $3 = 'production' or e.kind = $3)",
    )
    .bind(db.project)
    .bind(event.name())
    .bind(data.environment)
    .fetch_all(&mut **db)
    .await?;
    for webhook in listening {
        add_message(db, webhook, event.name(), &data).await?;
    }
    Ok(())
}

/// The other side sees that it can be reached and that it reads signatures.
pub async fn test(db: &mut ProjectDb, webhook: WebhookId) -> Result<(), Error> {
    add_message(db, webhook, TEST, &json!({})).await
}

async fn add_message(
    db: &mut ProjectDb,
    webhook: WebhookId,
    event: &'static str,
    data: &impl Serialize,
) -> Result<(), Error> {
    let project = db.project;
    let now = OffsetDateTime::now_utc().format(&Rfc3339);
    let body = json!({ "type": event, "timestamp": now.map_err(|_| Error::Internal)?, "project": project, "data": data });
    let id = MessageId::new();
    sqlx::query(
        "insert into webhook_messages (project_id, id, webhook_id, event, body) values ($1, $2, $3, $4, $5)",
    )
    .bind(project)
    .bind(id)
    .bind(webhook)
    .bind(event)
    .bind(body.to_string())
    .execute(&mut **db)
    .await?;
    // Whoever adds one takes the old ones away. There is no other time when the project is known.
    sqlx::query(
        "delete from webhook_messages where project_id = $1 and created_at < now() - interval '7 days'",
    )
    .bind(project)
    .execute(&mut **db)
    .await?;
    let task = Task::SendWebhook {
        project,
        message: id,
    };
    outbox::add_task(db, task, None).await
}

/// Whether the message still waits, and whether its webhook is on.
pub async fn message(
    db: &mut ProjectDb,
    id: MessageId,
) -> Result<Option<(MessageState, bool)>, Error> {
    let found = sqlx::query_as(
        "select m.state, w.off is null from webhook_messages m join webhooks w on w.project_id = m.project_id and w.id = m.webhook_id
         where m.project_id = $1 and m.id = $2 for update of m",
    );
    Ok(found
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Starts from the beginning.
pub async fn again(db: &mut ProjectDb, id: MessageId) -> Result<(), Error> {
    sqlx::query(
        "update webhook_messages set state = 'waiting', tries = 0, status = null, problem = null where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .execute(&mut **db)
    .await?;
    let project = db.project;
    let task = Task::SendWebhook {
        project,
        message: id,
    };
    outbox::add_task(db, task, None).await
}

#[derive(sqlx::FromRow)]
pub struct Waiting {
    pub webhook_id: WebhookId,
    pub body: String,
    pub created_at: OffsetDateTime,
    pub url: String,
    pub salt: Vec<u8>,
    /// Only while it still counts.
    pub old_salt: Option<Vec<u8>>,
    pub on: bool,
    pub environment_archived: bool,
    pub worked_at: Option<OffsetDateTime>,
    pub created_by: Option<UserId>,
}

pub async fn waiting(db: &mut ProjectDb, id: MessageId) -> Result<Option<Waiting>, Error> {
    let found = sqlx::query_as(
        "select m.webhook_id, m.body, m.created_at, w.url, w.salt, case when w.old_ends_at > now() then w.old_salt end as old_salt,
                w.off is null as on, e.archived_at is not null as environment_archived, w.worked_at, w.created_by
         from webhook_messages m join webhooks w on w.project_id = m.project_id and w.id = m.webhook_id
         join environments e on e.project_id = w.project_id and e.id = w.environment_id
         where m.project_id = $1 and m.id = $2 and m.state = 'waiting'",
    );
    Ok(found
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

pub async fn note(
    db: &mut ProjectDb,
    id: MessageId,
    state: MessageState,
    status: Option<i32>,
    problem: Option<Trouble>,
) -> Result<(), Error> {
    sqlx::query(
        "update webhook_messages set state = $3, status = $4, problem = $5, tries = tries + 1, tried_at = now()
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(state)
    .bind(status)
    .bind(problem)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn worked(db: &mut ProjectDb, id: WebhookId) -> Result<(), Error> {
    sqlx::query("update webhooks set worked_at = now() where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Returns false when it was off already.
pub async fn switch_off(db: &mut ProjectDb, id: WebhookId, why: Off) -> Result<bool, Error> {
    let done = sqlx::query(
        "update webhooks set off = $3 where project_id = $1 and id = $2 and off is null",
    );
    let done = done
        .bind(db.project)
        .bind(id)
        .bind(why)
        .execute(&mut **db)
        .await?;
    Ok(done.rows_affected() == 1)
}
