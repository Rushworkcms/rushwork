//! Sends the waiting emails and removes what has expired. Runs as its own process, and several may run at once.

pub mod letters;
pub mod outbox;

use std::{collections::HashMap, sync::Arc, time::Duration};

use anyhow::Context;
use ipnet::IpNet;
use lettre::{
    Address, AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Mailbox, MultiPart},
};
use secrecy::ExposeSecret;
use sqlx::PgPool;
use tokio::{
    sync::{Mutex, watch},
    time::Instant,
};
use url::Url;
use uuid::Uuid;

use crate::{
    config::{Key, Limits, MailSettings, Settings},
    error::Error,
    modules::{
        api_keys,
        auth::{
            domain::token::Token,
            infrastructure::{accounts, links, sessions},
        },
        collaboration, content, installation,
        media::{self, service::Desk},
        projects,
        projects::access::ProjectDb,
        usage,
        webhooks::sender::Sender,
        websites,
    },
    outgoing::Dns,
    storage::Storage,
};
use letters::{Letter, Site};
use outbox::{Job, Lane, Mail, Task};

const PAUSE: Duration = Duration::from_secs(2);
/// Shorter than the two minutes a worker holds a job.
const SEND_TIME: Duration = Duration::from_secs(30);
/// With the growing waits, this is about 7 hours.
const MOST_TRIES: i32 = 14;
const CLEAN_EVERY: Duration = Duration::from_secs(60 * 60);

pub struct Worker {
    database: PgPool,
    public_url: Url,
    from: Mailbox,
    transport: AsyncSmtpTransport<Tokio1Executor>,
    dns: Arc<dyn Dns>,
    storage: Option<Arc<Storage>>,
    scanner: Option<String>,
    probe: Option<Url>,
    limits: Limits,
    signing_key: Key,
    webhook_networks: Vec<IpNet>,
    /// How much work of one project may run at the same time, unless it has a limit of its own.
    share: i32,
    /// Whose job was taken last in each lane. Only one job is taken at a time, so the next one always knows the last turn,
    /// and the worker waits for the others with one connection instead of eleven.
    turns: Mutex<HashMap<Lane, Uuid>>,
}

enum Failure {
    /// The server refused this message for good.
    Final,
    Later,
}

impl From<Error> for Failure {
    fn from(_: Error) -> Self {
        Self::Later
    }
}

impl Worker {
    pub fn new(
        database: PgPool,
        settings: Settings,
        mail: MailSettings,
        dns: Arc<dyn Dns>,
    ) -> anyhow::Result<Self> {
        let transport =
            AsyncSmtpTransport::<Tokio1Executor>::from_url(mail.smtp_url.expose_secret())
                .ok()
                .context("SMTP_URL is not valid")?
                .timeout(Some(SEND_TIME))
                .build();
        Ok(Self {
            database,
            public_url: settings.public_url,
            from: mail.from,
            transport,
            dns,
            storage: settings
                .storage
                .map(Storage::new)
                .transpose()?
                .map(Arc::new),
            signing_key: settings.signing_key,
            webhook_networks: settings.webhook_networks,
            share: settings.limits.jobs,
            scanner: settings.scanner,
            probe: settings.probe,
            limits: settings.limits,
            turns: Mutex::default(),
        })
    }

    /// A job that has started is finished before the worker stops.
    pub async fn run(&self, stop: impl Future<Output = ()>) {
        let (stopping, stopped) = watch::channel(false);
        let webhooks = || self.follow(Lane::Webhooks, stopped.clone());
        tokio::join!(
            self.follow(Lane::Main, stopped.clone()),
            // Eight at once, and one project gets half of them at most, unless the owner of the server gave it more.
            // So neither a slow receiver nor a busy project holds up the others.
            webhooks(),
            webhooks(),
            webhooks(),
            webhooks(),
            webhooks(),
            webhooks(),
            webhooks(),
            webhooks(),
            // Only one: a large picture can need half the memory of the worker.
            self.follow(Lane::Slow, stopped.clone()),
            self.follow(Lane::Releases, stopped.clone()),
            async {
                stop.await;
                stopping.send_replace(true);
            }
        );
    }

    async fn follow(&self, lane: Lane, mut stopped: watch::Receiver<bool>) {
        let mut clean_at = Instant::now();
        loop {
            if lane == Lane::Main && Instant::now() >= clean_at {
                clean_at = Instant::now() + CLEAN_EVERY;
                if clean(&self.database).await.is_err() {
                    tracing::warn!("Old rows could not be removed. Trying again in an hour");
                }
            }
            let worked = self.work(lane).await.unwrap_or(false);
            let pause = if worked { Duration::ZERO } else { PAUSE };
            tokio::select! {
                biased;
                _ = stopped.wait_for(|stopped| *stopped) => break,
                () = tokio::time::sleep(pause) => {}
            }
        }
    }

    /// Returns false when nothing was waiting in any lane.
    pub async fn work_once(&self) -> Result<bool, Error> {
        Ok(self.work(Lane::Main).await?
            || self.work(Lane::Webhooks).await?
            || self.work(Lane::Slow).await?
            || self.work(Lane::Releases).await?)
    }

    async fn take(&self, lane: Lane) -> Result<Option<Job>, Error> {
        let mut turns = self.turns.lock().await;
        let last = turns.get(&lane).copied().unwrap_or_default();
        let job = outbox::take(&self.database, lane, last, self.share).await?;
        if let Some(job) = &job {
            turns.insert(lane, job.turn());
        }
        Ok(job)
    }

    async fn work(&self, lane: Lane) -> Result<bool, Error> {
        let Some(job) = self.take(lane).await? else {
            return Ok(false);
        };
        let done = if job.is_mail {
            self.deliver(&job).await
        } else {
            self.perform(&job).await
        };
        match done {
            Ok(()) => outbox::finish(&self.database, &job).await?,
            Err(Failure::Later) if job.tries < MOST_TRIES => {
                tracing::warn!(job = %job.id, tries = job.tries, "A job failed. Trying again later");
                outbox::try_later(&self.database, &job).await?;
            }
            Err(_) => {
                tracing::error!(job = %job.id, tries = job.tries, "A job failed. Giving up");
                outbox::give_up(&self.database, &job).await?;
            }
        }
        Ok(true)
    }

    /// The person who runs the server may have taken it away for a moment, so the job waits.
    fn storage(&self) -> Result<&Arc<Storage>, Failure> {
        self.storage.as_ref().ok_or(Failure::Later)
    }

    fn desk(&self) -> Result<Desk<'_>, Failure> {
        Ok(Desk {
            database: &self.database,
            storage: self.storage()?,
            scanner: self.scanner.as_deref(),
            probe: self.probe.as_ref(),
            limits: &self.limits,
        })
    }

    async fn perform(&self, job: &Job) -> Result<(), Failure> {
        let (database, dns) = (&self.database, self.dns.as_ref());
        match job.task() {
            Some(Task::EraseProject { project }) => {
                projects::service::erase(database, project).await?;
            }
            Some(Task::EraseEntry { project, entry }) => {
                content::entries::erase(database, project, entry).await?;
            }
            Some(Task::CheckMedia { project, media }) => {
                self.desk()?.check(project, media).await?;
            }
            Some(Task::ScanMedia { project, media }) => {
                self.desk()?.scan(project, media).await?;
            }
            Some(Task::HideMedia { project, media }) => {
                media::service::hide(database, self.storage()?, project, media).await?;
            }
            Some(Task::EraseMedia { project, media }) => {
                media::service::erase_ended(database, project, media).await?;
            }
            Some(Task::EraseVersion { project, version }) => {
                media::service::erase_version(database, project, version).await?;
            }
            Some(Task::EndMove { project, folder }) => {
                media::moves::end(database, project, &folder).await?;
            }
            Some(Task::DropUpload {
                project,
                media,
                upload,
            }) => {
                let upload = upload.as_deref();
                media::service::drop_upload(self.storage()?, project, media, upload).await?;
            }
            Some(Task::TidyUpload { project, media }) => {
                media::service::tidy(database, self.storage()?, project, media).await?;
            }
            Some(Task::EraseFiles { files, private, .. }) => {
                media::service::erase_files(self.storage()?, &files, private).await?;
            }
            Some(Task::CheckWebsite { project, website }) => {
                websites::check::record(database, dns, project, website).await?;
            }
            Some(Task::CheckAnswer { project, website }) => {
                websites::check::answer(database, dns, project, website).await?;
            }
            Some(Task::WarnAboutKey { project, key }) => {
                api_keys::service::warn(database, project, key).await?;
            }
            Some(Task::RunPlan { project, plan }) => {
                content::plans::run(database, self.storage.as_ref(), project, plan).await?;
            }
            Some(Task::RunRelease { project, release }) => {
                let storage = self.storage.as_ref();
                content::releases::run::run(database, storage, project, release, job.tries).await?;
            }
            Some(Task::RunTypeJob { project, of }) => {
                content::jobs::run::run(database, project, of, job.tries).await?;
            }
            Some(Task::SendWebhook { project, message }) => {
                let sender = Sender {
                    database,
                    dns,
                    key: &self.signing_key,
                    allowed: &self.webhook_networks,
                };
                let last = job.tries >= MOST_TRIES;
                if !sender.send(project, message, last).await? {
                    return Err(Failure::Later);
                }
            }
            None => return Err(Failure::Final),
        }
        Ok(())
    }

    async fn deliver(&self, job: &Job) -> Result<(), Failure> {
        let Some(mail) = job.mail() else {
            return Err(Failure::Final);
        };
        let Some((to, letter)) = self.compose(job, mail).await? else {
            return Ok(());
        };
        let to: Address = to.parse().map_err(|_| Failure::Final)?;
        let host = self.public_url.host_str().unwrap_or("localhost");
        let message = Message::builder()
            .from(self.from.clone())
            .to(to.into())
            .subject(letter.subject)
            // The same for every try, so a mail server can drop a second copy.
            .message_id(Some(format!("<{}@{host}>", job.id)))
            .multipart(MultiPart::alternative_plain_html(letter.text, letter.html))
            .map_err(|_| Failure::Final)?;
        match self.transport.send(message).await {
            Ok(_) => Ok(()),
            Err(error) => {
                // The full error can repeat the address of the person.
                tracing::warn!(code = ?error.status().map(|code| code.to_string()), timeout = error.is_timeout(), "The mail server refused or did not answer");
                Err(if error.is_permanent() {
                    Failure::Final
                } else {
                    Failure::Later
                })
            }
        }
    }

    /// Links get their token here, right before sending, so the waiting job never holds a usable one.
    /// `None` means the reason for the email is gone.
    async fn compose(&self, job: &Job, mail: Mail) -> Result<Option<(String, Letter)>, Error> {
        let database = &self.database;
        let name = installation::read(database).await?.public_name;
        let site = Site {
            name: &name,
            url: &self.public_url,
        };
        let token = Token::random()?;

        Ok(match mail {
            Mail::Nothing => None,
            Mail::ConfirmRegistration { registration } => {
                accounts::set_registration_token(database, registration, token.hash())
                    .await?
                    .map(|email| (email, site.confirm_registration(&token.text())))
            }
            Mail::ConfirmAddress { link } => links::activate(database, link, &token)
                .await?
                .map(|link| (link.email, site.confirm_address(&token.text()))),
            Mail::AlreadyHaveAccount { user } => accounts::reader(database, user)
                .await?
                .map(|reader| (reader.email, site.already_have_account())),
            Mail::Reset { user } => match accounts::reader(database, user).await? {
                Some(reader) if reader.confirmed => {
                    links::create_reset(database, user, &token).await?;
                    Some((reader.email, site.reset(&token.text())))
                }
                _ => None,
            },
            Mail::PasswordChanged { user, device } => accounts::reader(database, user)
                .await?
                .map(|reader| (reader.email, site.password_changed(job.created_at, &device))),
            Mail::NewDevice { session } => {
                sessions::describe(database, session).await?.map(|seen| {
                    (
                        seen.email,
                        site.new_device(job.created_at, &seen.device_label, &seen.address),
                    )
                })
            }
            Mail::TwoStep {
                user,
                change,
                device,
            } => accounts::reader(database, user)
                .await?
                .map(|reader| (reader.email, site.two_step(change, job.created_at, &device))),
            Mail::Access {
                user,
                change,
                device,
            } => accounts::reader(database, user)
                .await?
                .map(|reader| (reader.email, site.access(change, job.created_at, &device))),
            Mail::ConfirmNewAddress { link } => {
                match links::activate(database, link, &token).await? {
                    Some(link) => match link.taken_by {
                        Some(owner) => accounts::reader(database, owner)
                            .await?
                            .map(|reader| (reader.email, site.already_have_account())),
                        None => link
                            .new_email
                            .map(|email| (email, site.confirm_new_address(&token.text()))),
                    },
                    None => None,
                }
            }
            Mail::Invitation {
                project,
                invitation,
            } => {
                let mut db = ProjectDb::open(database, project).await?;
                let open = projects::store::read(&mut db).await?;
                let waiting = collaboration::store::invitation(&mut db, invitation).await?;
                let (Some(project), Some(waiting)) = (open, waiting) else {
                    return Ok(None);
                };
                collaboration::store::set_token(&mut db, invitation, &token).await?;
                db.commit().await?;
                let letter = site.invitation(
                    &project.name,
                    &waiting.invited_by,
                    &waiting.role,
                    &token.text(),
                );
                Some((waiting.email, letter))
            }
            Mail::Project {
                project,
                user,
                news,
            } => {
                let mut db = ProjectDb::open(database, project).await?;
                let project = projects::store::read_any(&mut db).await?;
                drop(db);
                match (project, accounts::reader(database, user).await?) {
                    (Some(project), Some(reader)) => Some((
                        reader.email,
                        site.project(news, &project.name, &project.slug, job.created_at),
                    )),
                    _ => None,
                }
            }
            Mail::EmailChangeWarning { link } => links::activate(database, link, &token)
                .await?
                .map(|link| (link.email, site.email_change_warning(&token.text()))),
        })
    }
}

/// Removes what no longer has a use. The audit log stays: this role cannot delete from it.
pub async fn clean(database: &PgPool) -> Result<(), Error> {
    for statement in [
        "delete from registrations where expires_at < now()",
        "delete from email_action_tokens where expires_at < now() - interval '1 day'",
        "delete from sessions where least(ends_at, idle_ends_at, ended_at) < now() - interval '30 days'",
        "delete from known_devices where last_seen_at < now() - interval '400 days'",
        "delete from sign_in_challenges where ends_at < now()",
        "delete from passkey_tries where ends_at < now()",
        "delete from provider_tries where ends_at < now()",
        "delete from mfa_authenticators where state = 'waiting' and created_at < now() - interval '1 day'",
        "delete from sign_in_failures where last_at < now() - interval '30 days'",
        "delete from outbox_jobs where coalesce(done_at, failed_at) < now() - interval '7 days'",
    ] {
        sqlx::query(statement).execute(database).await?;
    }
    usage::store::forget_old(database).await
}
