//! Looks for the DNS record of a website. Only the worker runs this.

use sqlx::PgPool;
use time::{Duration, OffsetDateTime};

use super::{
    dto::{Found, Website, WebsiteState},
    store,
};
use crate::{
    error::Error,
    middleware::client::Client,
    modules::{
        audit::{self, Action},
        projects::{
            access::ProjectDb,
            ids::{ProjectId, WebsiteId},
            service::tell_owners,
            store::sends_letters,
        },
    },
    outgoing::{self, Dns, Verdict},
    workers::outbox::{self, ProjectNews, Task},
};

const WEEK: Duration = Duration::days(7);

async fn find(
    database: &PgPool,
    project: ProjectId,
    website: WebsiteId,
) -> Result<Option<(ProjectDb, Website)>, Error> {
    let mut db = ProjectDb::open(database, project).await?;
    let found = store::read(&mut db, website).await?;
    Ok(found.map(|found| (db, found)))
}

/// Often at first, because the person is waiting, then slower.
fn next_check(website: &Website, now: OffsetDateTime) -> OffsetDateTime {
    let waited = now - (website.wait_ends_at - WEEK);
    now + match website.state {
        WebsiteState::Verified => Duration::days(1),
        _ if waited < Duration::hours(1) => Duration::minutes(2),
        _ if waited < Duration::days(1) => Duration::minutes(15),
        _ => Duration::hours(2),
    }
}

/// The check of a closed project goes on, so nobody gets a name back that they lost meanwhile. Its letters stop.
pub async fn record(
    database: &PgPool,
    dns: &dyn Dns,
    project: ProjectId,
    website: WebsiteId,
) -> Result<(), Error> {
    let Some((db, before)) = find(database, project, website).await? else {
        return Ok(());
    };
    if before.state == WebsiteState::Ended {
        return Ok(());
    }
    // No connection waits for DNS.
    drop(db);
    let replies = dns.texts(&before.record_name).await;
    let verdict = outgoing::verdict(&replies, &before.record_value);

    let Some((mut db, now)) = find(database, project, website).await? else {
        return Ok(());
    };
    // A new record was asked for while DNS answered. Its own check is on the way.
    if now.record_value != before.record_value || now.state == WebsiteState::Ended {
        return Ok(());
    }
    let letters = sends_letters(&mut db).await?;
    let client = Client::on_the_server();
    let target = ("website", website.0);
    let at = OffsetDateTime::now_utc();
    let found = match verdict {
        Verdict::Right => None,
        Verdict::Other => Some(Found::Other),
        Verdict::Nothing => Some(Found::Nothing),
        Verdict::NoAnswer => Some(Found::NoAnswer),
        Verdict::Disagree => Some(Found::Disagree),
    };
    let gone = matches!(verdict, Verdict::Other | Verdict::Nothing);

    if now.state == WebsiteState::Verified {
        let missing = gone || (now.missing_since.is_some() && found.is_some());
        let over = gone && now.missing_since.is_some_and(|since| at - since >= WEEK);
        let state = if over {
            WebsiteState::Ended
        } else {
            WebsiteState::Verified
        };
        store::save_check(&mut db, website, state, found, missing).await?;
        let news = if over {
            Some((Action::WebsiteOwnershipEnded, ProjectNews::WebsiteEnded))
        } else if gone && now.missing_since.is_none() {
            Some((Action::WebsiteRecordMissing, ProjectNews::WebsiteMissing))
        } else {
            None
        };
        if let Some((action, news)) = news {
            audit::record_in(&mut db, &client, action, None, target).await?;
            if letters {
                tell_owners(&mut db, news).await?;
            }
        }
    } else if found.is_none() {
        if store::verify(&mut db, website, &now.record_value).await? {
            audit::record_in(&mut db, &client, Action::WebsiteVerified, None, target).await?;
            if letters {
                tell_owners(&mut db, ProjectNews::WebsiteVerified).await?;
            }
            let task = Task::CheckAnswer { project, website };
            outbox::add_task(&mut db, task, None).await?;
        } else {
            drop(db);
            db = ProjectDb::open(database, project).await?;
            let state = wait_or_end(&now, at, WebsiteState::Taken);
            store::save_check(&mut db, website, state, None, false).await?;
        }
    } else {
        let state = wait_or_end(&now, at, WebsiteState::Waiting);
        store::save_check(&mut db, website, state, found, false).await?;
    }

    if let Some(after) = store::read(&mut db, website).await?
        && after.state != WebsiteState::Ended
    {
        let task = Task::CheckWebsite { project, website };
        outbox::replace_task(&mut db, task, next_check(&after, at)).await?;
    }
    db.commit().await
}

fn wait_or_end(website: &Website, now: OffsetDateTime, state: WebsiteState) -> WebsiteState {
    if now >= website.wait_ends_at {
        WebsiteState::Ended
    } else {
        state
    }
}

/// Opens the website once. Only a proven name of an open project is ever contacted.
pub async fn answer(
    database: &PgPool,
    dns: &dyn Dns,
    project: ProjectId,
    website: WebsiteId,
) -> Result<(), Error> {
    let Some((mut db, found)) = find(database, project, website).await? else {
        return Ok(());
    };
    if found.state != WebsiteState::Verified || !sends_letters(&mut db).await? {
        return Ok(());
    }
    drop(db);
    let answers = outgoing::answers(dns, &found.host).await.is_ok();
    let mut db = ProjectDb::open(database, project).await?;
    store::save_answer(&mut db, website, answers).await?;
    db.commit().await
}
