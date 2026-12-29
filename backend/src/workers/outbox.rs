//! Emails wait here as rows. A row is saved together with the change it belongs to, or not at all.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::{PgConnection, PgPool};
use time::OffsetDateTime;
use uuid::Uuid;

use crate::{
    error::Error,
    modules::{
        auth::domain::{
            ids::{LinkId, SessionId, UserId},
            provider::Provider,
        },
        projects::ids::{
            EntryId, InvitationId, KeyId, MediaId, MessageId, PlanId, ProjectId, WebsiteId,
        },
    },
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum Mail {
    /// Written when there is nobody to write to, so that both cases do the same work.
    Nothing,
    ConfirmRegistration {
        registration: Uuid,
    },
    ConfirmAddress {
        link: LinkId,
    },
    AlreadyHaveAccount {
        user: UserId,
    },
    Reset {
        user: UserId,
    },
    PasswordChanged {
        user: UserId,
        device: String,
    },
    NewDevice {
        session: SessionId,
    },
    TwoStep {
        user: UserId,
        change: TwoStepChange,
        device: String,
    },
    /// A new way into the account, or one less.
    Access {
        user: UserId,
        change: AccessChange,
        device: String,
    },
    ConfirmNewAddress {
        link: LinkId,
    },
    EmailChangeWarning {
        link: LinkId,
    },
    Invitation {
        project: ProjectId,
        invitation: InvitationId,
    },
    /// For someone who already belongs to the project.
    Project {
        project: ProjectId,
        user: UserId,
        news: ProjectNews,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectNews {
    Deleted,
    Suspended,
    Opened,
    WebsiteVerified,
    WebsiteMissing,
    WebsiteEnded,
    KeyEndsSoon,
    KeyEndsTomorrow,
    /// The other side of a webhook does not answer, or wants nothing more.
    WebhookOff,
    /// The time of a plan came, and it could not be done.
    PlanFailed,
}

/// Work for the worker that is no email.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "payload", rename_all = "snake_case")]
pub enum Task {
    EraseProject {
        project: ProjectId,
    },
    EraseEntry {
        project: ProjectId,
        entry: EntryId,
    },
    CheckMedia {
        project: ProjectId,
        media: MediaId,
    },
    TidyUpload {
        project: ProjectId,
        media: MediaId,
    },
    EraseFiles {
        files: Vec<String>,
    },
    CheckWebsite {
        project: ProjectId,
        website: WebsiteId,
    },
    CheckAnswer {
        project: ProjectId,
        website: WebsiteId,
    },
    WarnAboutKey {
        project: ProjectId,
        key: KeyId,
    },
    RunPlan {
        project: ProjectId,
        plan: PlanId,
    },
    SendWebhook {
        project: ProjectId,
        message: MessageId,
    },
}

/// Other computers can take their time. They have a lane of their own, so no email waits for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Lane {
    Main,
    Webhooks,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TwoStepChange {
    TurnedOn,
    AppReplaced,
    TurnedOff,
    ResetOnServer,
    CodesRenewed,
    RecoveryCodeUsed,
    /// Somebody has the password and guesses codes.
    CodesRefused,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccessChange {
    PasskeyAdded,
    PasskeyRemoved,
    Connected { provider: Provider },
    Disconnected { provider: Provider },
}

pub async fn add(db: &mut PgConnection, mail: Mail) -> Result<(), Error> {
    save(db, mail, true, Lane::Main, None).await
}

/// Runs right away, or at the given time.
pub async fn add_task(
    db: &mut PgConnection,
    task: Task,
    at: Option<OffsetDateTime>,
) -> Result<(), Error> {
    let lane = match task {
        Task::SendWebhook { .. } => Lane::Webhooks,
        _ => Lane::Main,
    };
    save(db, task, false, lane, at).await
}

/// Like `add_task`, and an older one that still waits is dropped.
pub async fn replace_task(
    db: &mut PgConnection,
    task: Task,
    at: OffsetDateTime,
) -> Result<(), Error> {
    let value = serde_json::to_value(&task).map_err(|_| Error::Internal)?;
    sqlx::query(
        "delete from outbox_jobs where kind = $1 and payload = $2 and not mail and done_at is null and failed_at is null",
    )
    .bind(value.get("kind").and_then(Value::as_str))
    .bind(value.get("payload"))
    .execute(&mut *db)
    .await?;
    add_task(db, task, Some(at)).await
}

async fn save(
    db: &mut PgConnection,
    job: impl Serialize,
    mail: bool,
    lane: Lane,
    at: Option<OffsetDateTime>,
) -> Result<(), Error> {
    let value = serde_json::to_value(job).map_err(|_| Error::Internal)?;
    sqlx::query("insert into outbox_jobs (id, kind, payload, mail, lane, run_at) values ($1, $2, $3, $4, $5, coalesce($6, now()))")
        .bind(Uuid::now_v7())
        .bind(value.get("kind").and_then(Value::as_str))
        .bind(value.get("payload").cloned().unwrap_or_else(|| json!({})))
        .bind(mail)
        .bind(lane)
        .bind(at)
        .execute(db)
        .await?;
    Ok(())
}

/// True when emails wait for longer than two minutes. It is the same answer for everyone.
pub async fn is_slow(database: &PgPool) -> Result<bool, Error> {
    let slow = sqlx::query_scalar(
        "select exists (select 1 from outbox_jobs
                        where mail and done_at is null and failed_at is null and created_at < now() - interval '2 minutes')",
    );
    Ok(slow.fetch_one(database).await?)
}

#[derive(sqlx::FromRow)]
pub struct Job {
    pub id: Uuid,
    kind: String,
    payload: Value,
    #[sqlx(rename = "mail")]
    pub is_mail: bool,
    pub tries: i32,
    pub created_at: OffsetDateTime,
}

impl Job {
    pub fn mail(&self) -> Option<Mail> {
        let value = if self.kind == "nothing" {
            json!({ "kind": self.kind })
        } else {
            json!({ "kind": self.kind, "payload": self.payload })
        };
        serde_json::from_value(value).ok()
    }

    pub fn task(&self) -> Option<Task> {
        serde_json::from_value(json!({ "kind": self.kind, "payload": self.payload })).ok()
    }
}

/// Takes one job for two minutes. Another worker skips it, and gets it if this one stops halfway.
pub async fn take(database: &PgPool, lane: Lane) -> Result<Option<Job>, Error> {
    let job = sqlx::query_as(
        "update outbox_jobs set tries = tries + 1, leased_until = now() + interval '2 minutes'
         where id = (select id from outbox_jobs
                     where lane = $1 and done_at is null and failed_at is null and run_at <= now() and (leased_until is null or leased_until < now())
                     order by run_at, id limit 1 for update skip locked)
         returning id, kind, payload, mail, tries, created_at",
    );
    Ok(job.bind(lane).fetch_optional(database).await?)
}

pub async fn finish(database: &PgPool, job: &Job) -> Result<(), Error> {
    sqlx::query(
        "update outbox_jobs set done_at = now(), payload = '{}', leased_until = null where id = $1",
    )
    .bind(job.id)
    .execute(database)
    .await?;
    Ok(())
}

/// Waits 30 seconds, then a minute, then two, up to an hour.
pub async fn try_later(database: &PgPool, job: &Job) -> Result<(), Error> {
    sqlx::query(
        "update outbox_jobs set leased_until = null, run_at = now() + least(30 * power(2, tries - 1), 3600) * interval '1 second'
         where id = $1",
    )
    .bind(job.id)
    .execute(database)
    .await?;
    Ok(())
}

pub async fn give_up(database: &PgPool, job: &Job) -> Result<(), Error> {
    sqlx::query("update outbox_jobs set failed_at = now(), payload = '{}', leased_until = null where id = $1")
        .bind(job.id)
        .execute(database)
        .await?;
    Ok(())
}
