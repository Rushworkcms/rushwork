//! The worker's part: one message, one try.

use std::time::Duration;

use axum::http::{StatusCode, header};
use ipnet::IpNet;
use sqlx::PgPool;
use time::OffsetDateTime;
use url::Url;

use super::{
    dto::{MessageState, Off, Trouble},
    signature::Secret,
    store::{self, Waiting},
};
use crate::{
    config::Key,
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        projects::{
            self,
            access::ProjectDb,
            ids::{MessageId, ProjectId},
            service::tell_whoever,
        },
    },
    outgoing::{self, Dns, Unreachable},
    workers::outbox::ProjectNews,
};

const PATIENCE: Duration = Duration::from_secs(10);

pub struct Sender<'a> {
    pub database: &'a PgPool,
    pub dns: &'a dyn Dns,
    pub key: &'a Key,
    /// Private networks that the person who runs the server opened on purpose.
    pub allowed: &'a [IpNet],
}

impl Sender<'_> {
    /// Returns false when it should be tried again later. `last` means that there is no later.
    pub async fn send(
        &self,
        project: ProjectId,
        message: MessageId,
        last: bool,
    ) -> Result<bool, Error> {
        let mut db = ProjectDb::open(self.database, project).await?;
        let open = projects::store::read(&mut db).await?;
        let Some(waiting) = store::waiting(&mut db, message).await? else {
            return Ok(true);
        };
        let open = open.is_some_and(|project| project.suspended_at.is_none());
        if !waiting.on || !open {
            store::note(&mut db, message, MessageState::Failed, None, None).await?;
            db.commit().await?;
            return Ok(true);
        }
        // Nothing is held open while the other side takes its time.
        db.commit().await?;

        let answer = self.post(project, message, &waiting).await;
        let mut db = ProjectDb::open(self.database, project).await?;
        let (status, problem) = match answer {
            Ok(status) if status.is_success() => (Some(status), None),
            Ok(status) => (Some(status), Some(Trouble::Refused)),
            Err(Unreachable::NoAddress) => (None, Some(Trouble::NoAddress)),
            Err(Unreachable::Forbidden) => (None, Some(Trouble::Forbidden)),
            Err(Unreachable::NoAnswer) => (None, Some(Trouble::NoAnswer)),
        };
        let gone = status == Some(StatusCode::GONE);
        let state = match problem {
            None => MessageState::Delivered,
            Some(_) if last || gone => MessageState::Failed,
            Some(_) => MessageState::Waiting,
        };
        let status = status.map(|status| i32::from(status.as_u16()));
        store::note(&mut db, message, state, status, problem).await?;
        let nothing_works = waiting.worked_at.is_none_or(|at| at < waiting.created_at);
        match state {
            MessageState::Delivered => store::worked(&mut db, waiting.webhook_id).await?,
            MessageState::Failed if gone => give_up(&mut db, &waiting, Off::Gone).await?,
            MessageState::Failed if nothing_works => {
                give_up(&mut db, &waiting, Off::Failing).await?;
            }
            _ => {}
        }
        db.commit().await?;
        Ok(state != MessageState::Waiting)
    }

    async fn post(
        &self,
        project: ProjectId,
        message: MessageId,
        waiting: &Waiting,
    ) -> Result<StatusCode, Unreachable> {
        let url = Url::parse(&waiting.url).map_err(|_| Unreachable::NoAddress)?;
        let host = url.host_str().ok_or(Unreachable::NoAddress)?;
        let port = url.port_or_known_default().ok_or(Unreachable::NoAddress)?;
        // Without encryption it only goes where the person who runs the server allowed it.
        let public = url.scheme() == "https";
        let client =
            outgoing::client_for(self.dns, host, port, public, self.allowed, PATIENCE).await?;

        let id = message.0.to_string();
        let now = OffsetDateTime::now_utc().unix_timestamp();
        let sign = |salt: &[u8]| {
            Secret::of(self.key, project, waiting.webhook_id, salt).sign(&id, now, &waiting.body)
        };
        let salts = [Some(&waiting.salt), waiting.old_salt.as_ref()];
        let signatures: Vec<_> = salts.into_iter().flatten().map(|salt| sign(salt)).collect();
        let answer = client
            .post(url.clone())
            .header(header::CONTENT_TYPE, "application/json")
            .header("webhook-id", &id)
            .header("webhook-timestamp", now)
            .header("webhook-signature", signatures.join(" "))
            .body(waiting.body.clone())
            .send()
            .await;
        // The error can repeat the address, so it is not logged. The body of an answer is never read.
        answer
            .map(|answer| answer.status())
            .map_err(|_| Unreachable::NoAnswer)
    }
}

async fn give_up(db: &mut ProjectDb, waiting: &Waiting, why: Off) -> Result<(), Error> {
    if !store::switch_off(db, waiting.webhook_id, why).await? {
        return Ok(());
    }
    let target = ("webhook", waiting.webhook_id.0);
    let client = Client::at_its_time();
    audit::record_in(db, &client, Action::WebhookSwitchedOff, None, target).await?;
    tell_whoever(db, waiting.created_by, ProjectNews::WebhookOff).await
}
