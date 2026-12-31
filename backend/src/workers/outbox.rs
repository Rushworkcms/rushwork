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
        projects::{
            access::ProjectDb,
            ids::{
                EntryId, FileVersionId, InvitationId, KeyId, MediaId, MessageId, PlanId, ProjectId,
                ReleaseId, TypeId, WebsiteId,
            },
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
        project: ProjectId,
        files: Vec<String>,
        /// Missing in jobs from before there was a private bucket.
        #[serde(default)]
        private: bool,
    },
    /// An upload that somebody stopped. `upload` is the storage's name for one in parts.
    DropUpload {
        project: ProjectId,
        media: MediaId,
        upload: Option<String>,
    },
    /// Look for viruses again.
    ScanMedia {
        project: ProjectId,
        media: MediaId,
    },
    /// Close the address of a file in the trash.
    HideMedia {
        project: ProjectId,
        media: MediaId,
    },
    EraseMedia {
        project: ProjectId,
        media: MediaId,
    },
    EraseVersion {
        project: ProjectId,
        version: FileVersionId,
    },
    /// The time of a copy between the buckets is over.
    EndMove {
        project: ProjectId,
        folder: String,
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
    RunRelease {
        project: ProjectId,
        release: ReleaseId,
    },
    /// The next steps of what follows the publishing of a type.
    RunTypeJob {
        project: ProjectId,
        of: TypeId,
    },
    SendWebhook {
        project: ProjectId,
        message: MessageId,
    },
}

/// Other computers can take their time, and so can large work. Both have lanes of their own, so no email waits for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, sqlx::Type)]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum Lane {
    Main,
    Webhooks,
    /// Files, DNS servers and websites.
    Slow,
    /// A thousand entries at once.
    Releases,
}

impl Lane {
    /// Longer than its longest job. A large file is copied, read by the virus scanner and looked into, with 8 minutes at most for each.
    const fn minutes(self) -> i32 {
        match self {
            Self::Main | Self::Webhooks => 2,
            Self::Releases => 15,
            Self::Slow => 30,
        }
    }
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
        Task::RunRelease { .. } => Lane::Releases,
        Task::CheckMedia { .. }
        | Task::TidyUpload { .. }
        | Task::EraseFiles { .. }
        | Task::DropUpload { .. }
        | Task::ScanMedia { .. }
        | Task::HideMedia { .. }
        | Task::CheckWebsite { .. }
        | Task::CheckAnswer { .. }
        | Task::RunTypeJob { .. } => Lane::Slow,
        Task::EraseProject { .. }
        | Task::EraseEntry { .. }
        | Task::EraseMedia { .. }
        | Task::EraseVersion { .. }
        | Task::EndMove { .. }
        | Task::WarnAboutKey { .. }
        | Task::RunPlan { .. } => Lane::Main,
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
    /// New each time somebody takes it.
    leased_by: Uuid,
    kind: String,
    payload: Value,
    #[sqlx(rename = "mail")]
    pub is_mail: bool,
    pub tries: i32,
    pub created_at: OffsetDateTime,
    /// `None` for the emails of accounts.
    project_id: Option<Uuid>,
}

impl Job {
    /// The place of its project in the row. All emails of accounts share one.
    pub fn turn(&self) -> Uuid {
        self.project_id.unwrap_or_default()
    }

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

/// Takes one job for a while. Another worker skips it, and gets it if this one stops halfway.
///
/// The projects take turns: the job comes from the first project after `turn` that has one waiting. A thousand jobs
/// of one project then hold up a job of another project by one job, and not by a thousand.
/// A project that already has its share of work running is passed over, and its jobs keep waiting.
/// `share` is for projects without a limit of their own. The main lane has no share, because its work is short
/// and an email must not wait for a large file.
pub async fn take(
    database: &PgPool,
    lane: Lane,
    turn: Uuid,
    share: i32,
) -> Result<Option<Job>, Error> {
    let mut db = database.begin().await?;
    // Two workers that count at the same moment would both see the last free place.
    sqlx::query("select pg_advisory_xact_lock(hashtext('rushwork.take'))")
        .execute(&mut *db)
        .await?;
    let job = sqlx::query_as(
        "with full_projects as materialized (
             select project_id from outbox_jobs
             where $1 <> 'main' and lane <> 'main' and project_id is not null and leased_until > now()
             group by project_id having count(*) >= coalesce(jobs_allowed(project_id), $5)
         )
         update outbox_jobs set tries = tries + 1, leased_by = $2, leased_until = now() + make_interval(mins => $3)
         where id = coalesce(
             (select id from outbox_jobs
              where lane = $1 and done_at is null and failed_at is null and run_at <= now() and (leased_until is null or leased_until < now())
                and coalesce(project_id, '00000000-0000-0000-0000-000000000000') > $4
                and not exists (select from full_projects f where f.project_id = outbox_jobs.project_id)
              order by coalesce(project_id, '00000000-0000-0000-0000-000000000000'), run_at, id limit 1 for update skip locked),
             (select id from outbox_jobs
              where lane = $1 and done_at is null and failed_at is null and run_at <= now() and (leased_until is null or leased_until < now())
                and coalesce(project_id, '00000000-0000-0000-0000-000000000000') <= $4
                and not exists (select from full_projects f where f.project_id = outbox_jobs.project_id)
              order by coalesce(project_id, '00000000-0000-0000-0000-000000000000'), run_at, id limit 1 for update skip locked))
         returning id, leased_by, kind, payload, mail, tries, created_at, project_id",
    )
    .bind(lane)
    .bind(Uuid::now_v7())
    .bind(lane.minutes())
    .bind(turn)
    .bind(share)
    .fetch_optional(&mut *db)
    .await?;
    db.commit().await?;
    Ok(job)
}

/// How much work of one project runs at this moment.
pub async fn running(db: &mut ProjectDb) -> Result<i64, Error> {
    let running = sqlx::query_scalar(
        "select count(*) from outbox_jobs where project_id = $1 and lane <> 'main' and leased_until > now()",
    );
    Ok(running.bind(db.project).fetch_one(&mut **db).await?)
}

/// This and the next two change nothing when another worker has taken the job meanwhile.
pub async fn finish(database: &PgPool, job: &Job) -> Result<(), Error> {
    sqlx::query(
        "update outbox_jobs set done_at = now(), payload = '{}', leased_until = null, leased_by = null where id = $1 and leased_by = $2",
    )
    .bind(job.id)
    .bind(job.leased_by)
    .execute(database)
    .await?;
    Ok(())
}

/// Waits 30 seconds, then a minute, then two, up to an hour.
pub async fn try_later(database: &PgPool, job: &Job) -> Result<(), Error> {
    sqlx::query(
        "update outbox_jobs set leased_until = null, leased_by = null, run_at = now() + least(30 * power(2, tries - 1), 3600) * interval '1 second'
         where id = $1 and leased_by = $2",
    )
    .bind(job.id)
    .bind(job.leased_by)
    .execute(database)
    .await?;
    Ok(())
}

pub async fn give_up(database: &PgPool, job: &Job) -> Result<(), Error> {
    sqlx::query(
        "update outbox_jobs set failed_at = now(), payload = '{}', leased_until = null, leased_by = null where id = $1 and leased_by = $2",
    )
    .bind(job.id)
    .bind(job.leased_by)
    .execute(database)
    .await?;
    Ok(())
}
