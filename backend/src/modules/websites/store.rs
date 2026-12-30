use sqlx::error::ErrorKind;

use super::{
    dto::{Environment, EnvironmentKind, Found, Place, Website, WebsiteState},
    host,
};
use crate::{
    error::Error,
    modules::{
        auth::domain::token::Token,
        projects::{
            access::ProjectDb,
            ids::{EnvironmentId, WebsiteId},
        },
    },
};

/// Returns production. `preview_origin` is for development.
pub async fn add_starting_environments(
    db: &mut ProjectDb,
    staging: bool,
    preview_origin: Option<&str>,
) -> Result<EnvironmentId, Error> {
    let production = add_environment(db, EnvironmentKind::Production)
        .await?
        .ok_or(Error::Internal)?;
    let development = add_environment(db, EnvironmentKind::Development)
        .await?
        .ok_or(Error::Internal)?;
    if preview_origin.is_some() {
        set_preview_origin(db, development, preview_origin).await?;
    }
    if staging {
        add_environment(db, EnvironmentKind::Staging).await?;
    }
    Ok(production)
}

/// `None` when the project has one of this kind.
pub async fn add_environment(
    db: &mut ProjectDb,
    kind: EnvironmentKind,
) -> Result<Option<EnvironmentId>, Error> {
    let id = EnvironmentId::new();
    let added = sqlx::query(
        "insert into environments (project_id, id, kind) values ($1, $2, $3) on conflict do nothing",
    )
    .bind(db.project)
    .bind(id)
    .bind(kind)
    .execute(&mut **db)
    .await?;
    if added.rows_affected() == 0 {
        return Ok(None);
    }
    // Staging shows what production shows, so it needs the same types from the first minute.
    if kind == EnvironmentKind::Staging {
        sqlx::query(
            "insert into environment_types (project_id, environment_id, number, types)
             select c.project_id, $2, 1, c.types from environment_types c
             join environments e on e.project_id = c.project_id and e.id = c.environment_id
             where c.project_id = $1 and e.kind = 'production' order by c.number desc limit 1",
        )
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    }
    Ok(Some(id))
}

macro_rules! preview_works {
    () => {
        "coalesce(e.preview_origin like 'http://localhost%' or exists (
             select 1 from websites w where w.project_id = e.project_id and w.environment_id = e.id
             and w.state = 'verified' and 'https://' || w.host = e.preview_origin), false) as preview_works"
    };
}

/// Counts nothing, because every page of a project asks for these.
pub async fn places(db: &mut ProjectDb) -> Result<Vec<Place>, Error> {
    let places = sqlx::query_as(concat!(
        "select e.id, e.kind, e.archived_at, ",
        preview_works!(),
        " from environments e where e.project_id = $1
         order by array_position(array['production', 'staging', 'development'], e.kind)"
    ));
    Ok(places.bind(db.project).fetch_all(&mut **db).await?)
}

/// All of them, or the one with this ID.
pub async fn environments(
    db: &mut ProjectDb,
    id: Option<EnvironmentId>,
) -> Result<Vec<Environment>, Error> {
    let environments = sqlx::query_as(
        concat!("select e.id, e.kind, e.archived_at, e.preview_origin, ", preview_works!(), ",
                (select count(*) from websites w where w.project_id = e.project_id and w.environment_id = e.id) as websites,
                (select count(*) from api_keys k where k.project_id = e.project_id and k.environment_id = e.id
                 and k.revoked_at is null and (k.ends_at is null or k.ends_at > now())) as keys, d.published, d.published_at,
                (select jsonb_build_object('types', jsonb_array_length(c.types), 'at', c.released_at, 'by', a.name, 'release', c.release_id, 'number', r.number)
                 from environment_types c left join releases r on r.project_id = c.project_id and r.id = c.release_id
                 left join actors a on a.id = c.released_by
                 where c.project_id = e.project_id and c.environment_id = e.id order by c.number desc limit 1) as released,
                (select jsonb_build_object('id', r.id, 'number', r.number, 'state', r.state, 'started_at', r.started_at)
                 from releases r where r.project_id = e.project_id and r.to_id = e.id order by r.number desc limit 1) as last_release
         from environments e cross join lateral (
             select count(distinct p.entry_id) as published, max(p.published_at) as published_at
             from published_documents p where p.project_id = e.project_id and p.environment_id = e.id
         ) d where e.project_id = $1 and ($2::uuid is null or e.id = $2)
         order by array_position(array['production', 'staging', 'development'], e.kind)"),
    );
    Ok(environments
        .bind(db.project)
        .bind(id)
        .fetch_all(&mut **db)
        .await?)
}

pub struct EnvironmentRow {
    pub id: EnvironmentId,
    pub archived: bool,
}

pub async fn environment(
    db: &mut ProjectDb,
    kind: EnvironmentKind,
) -> Result<Option<EnvironmentRow>, Error> {
    let row: Option<(EnvironmentId, bool)> = sqlx::query_as(
        "select id, archived_at is not null from environments where project_id = $1 and kind = $2",
    )
    .bind(db.project)
    .bind(kind)
    .fetch_optional(&mut **db)
    .await?;
    Ok(row.map(|(id, archived)| EnvironmentRow { id, archived }))
}

pub async fn environment_kind(
    db: &mut ProjectDb,
    id: EnvironmentId,
) -> Result<Option<EnvironmentKind>, Error> {
    let kind =
        sqlx::query_scalar("select kind from environments where project_id = $1 and id = $2");
    Ok(kind
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Whether pages from here belong to this environment. Letter by letter: no pattern, no `null`, no subdomain.
pub async fn is_origin(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    kind: EnvironmentKind,
    origin: &str,
) -> Result<bool, Error> {
    if kind == EnvironmentKind::Development && host::is_localhost(origin) {
        return Ok(true);
    }
    let allowed = sqlx::query_scalar(
        "select exists (select 1 from websites
                        where project_id = $1 and environment_id = $2 and state = 'verified' and 'https://' || host = $3)",
    );
    Ok(allowed
        .bind(db.project)
        .bind(environment)
        .bind(origin)
        .fetch_one(&mut **db)
        .await?)
}

/// `None` also when the website is not verified any more.
pub async fn preview_origin(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    kind: EnvironmentKind,
) -> Result<Option<String>, Error> {
    let origin: Option<String> = sqlx::query_scalar(
        "select preview_origin from environments where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(environment)
    .fetch_one(&mut **db)
    .await?;
    Ok(match origin {
        Some(origin) if is_origin(db, environment, kind, &origin).await? => Some(origin),
        _ => None,
    })
}

pub async fn set_preview_origin(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    origin: Option<&str>,
) -> Result<(), Error> {
    sqlx::query("update environments set preview_origin = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(environment)
        .bind(origin)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Returns false when it was in that state already.
pub async fn archive_environment(
    db: &mut ProjectDb,
    id: EnvironmentId,
    archived: bool,
) -> Result<bool, Error> {
    let done = sqlx::query(
        "update environments set archived_at = case when $3 then now() end
         where project_id = $1 and id = $2 and (archived_at is not null) <> $3",
    )
    .bind(db.project)
    .bind(id)
    .bind(archived)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

fn proof() -> Result<String, Error> {
    Ok(format!("token={} expiry=never", Token::random()?.text()))
}

/// `None` when this project has the name already.
pub async fn add(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    host: &str,
    name: &str,
) -> Result<Option<WebsiteId>, Error> {
    let id = WebsiteId::new();
    let added = sqlx::query(
        "insert into websites (project_id, id, environment_id, host, proof, name) values ($1, $2, $3, $4, $5, $6)
         on conflict (project_id, host) do nothing",
    )
    .bind(db.project)
    .bind(id)
    .bind(environment)
    .bind(host)
    .bind(proof()?)
    .bind(name)
    .execute(&mut **db)
    .await?;
    Ok((added.rows_affected() == 1).then_some(id))
}

fn readable(mut website: Website) -> Website {
    website.readable = host::readable(&website.host);
    website
}

/// All of them, verified or not.
pub async fn count(db: &mut ProjectDb) -> Result<i64, Error> {
    let count = sqlx::query_scalar("select count(*) from websites where project_id = $1");
    Ok(count.bind(db.project).fetch_one(&mut **db).await?)
}

pub async fn list(db: &mut ProjectDb) -> Result<Vec<Website>, Error> {
    let websites = sqlx::query_as(
        "select w.id, w.host, w.name, w.main, e.kind as environment, w.state, w.wait_ends_at, w.verified_at, w.checked_at, w.found, w.missing_since,
                w.ended_at, w.answers, w.answer_checked_at, '_rushwork-challenge.' || w.host as record_name, w.proof as record_value
         from websites w join environments e on e.project_id = w.project_id and e.id = w.environment_id
         where w.project_id = $1 order by w.host limit 500",
    );
    let websites: Vec<Website> = websites.bind(db.project).fetch_all(&mut **db).await?;
    Ok(websites.into_iter().map(readable).collect())
}

pub async fn read(db: &mut ProjectDb, id: WebsiteId) -> Result<Option<Website>, Error> {
    let website = sqlx::query_as(
        "select w.id, w.host, w.name, w.main, e.kind as environment, w.state, w.wait_ends_at, w.verified_at, w.checked_at, w.found, w.missing_since,
                w.ended_at, w.answers, w.answer_checked_at, '_rushwork-challenge.' || w.host as record_name, w.proof as record_value
         from websites w join environments e on e.project_id = w.project_id and e.id = w.environment_id
         where w.project_id = $1 and w.id = $2",
    );
    let website: Option<Website> = website
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?;
    Ok(website.map(readable))
}

pub async fn rename(db: &mut ProjectDb, id: WebsiteId, name: &str) -> Result<(), Error> {
    sqlx::query("update websites set name = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(name)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// The one before gives its place first, because the database allows only one.
pub async fn set_main(db: &mut ProjectDb, id: WebsiteId, main: bool) -> Result<(), Error> {
    sqlx::query("update websites set main = false where project_id = $1 and main")
        .bind(db.project)
        .execute(&mut **db)
        .await?;
    sqlx::query("update websites set main = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(main)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Its proof and its state stay, because the name still belongs to the same people.
pub async fn move_to(
    db: &mut ProjectDb,
    id: WebsiteId,
    environment: EnvironmentId,
) -> Result<(), Error> {
    sqlx::query("update websites set environment_id = $3 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(environment)
        .execute(&mut **db)
        .await?;
    Ok(())
}

pub async fn remove(db: &mut ProjectDb, id: WebsiteId) -> Result<bool, Error> {
    let removed = sqlx::query("delete from websites where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(removed.rows_affected() == 1)
}

/// Always another value: an old record still in DNS says nothing about who owns the name today.
pub async fn start_again(db: &mut ProjectDb, id: WebsiteId) -> Result<bool, Error> {
    let started = sqlx::query(
        "update websites set proof = $3, state = 'waiting', wait_ends_at = now() + interval '7 days', verified_at = null,
                checked_at = null, missing_since = null, ended_at = null, found = null, answers = null, answer_checked_at = null
         where project_id = $1 and id = $2 and state <> 'verified'",
    )
    .bind(db.project)
    .bind(id)
    .bind(proof()?)
    .execute(&mut **db)
    .await?;
    Ok(started.rows_affected() == 1)
}

/// Returns false when another project has the name. The transaction is over then.
/// `proof` is the value that was found, so a claim that changed meanwhile is not confirmed by it.
pub async fn verify(db: &mut ProjectDb, id: WebsiteId, proof: &str) -> Result<bool, Error> {
    let verified = sqlx::query(
        "update websites set state = 'verified', verified_at = now(), checked_at = now(), missing_since = null, found = null
         where project_id = $1 and id = $2 and proof = $3 and state in ('waiting', 'taken')",
    )
    .bind(db.project)
    .bind(id)
    .bind(proof)
    .execute(&mut **db)
    .await;
    match verified {
        Ok(_) => Ok(true),
        Err(sqlx::Error::Database(error)) if error.kind() == ErrorKind::UniqueViolation => {
            Ok(false)
        }
        Err(error) => Err(error.into()),
    }
}

/// Saves what a check found, for everything but a new verification.
pub async fn save_check(
    db: &mut ProjectDb,
    id: WebsiteId,
    state: WebsiteState,
    found: Option<Found>,
    missing: bool,
) -> Result<(), Error> {
    sqlx::query(
        "update websites set state = $3, checked_at = now(), found = $4,
                missing_since = case when $5 then coalesce(missing_since, now()) end,
                ended_at = case when $3 = 'ended' then now() end
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(state)
    .bind(found)
    .bind(missing)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn save_answer(db: &mut ProjectDb, id: WebsiteId, answers: bool) -> Result<(), Error> {
    sqlx::query(
        "update websites set answers = $3, answer_checked_at = now() where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(answers)
    .execute(&mut **db)
    .await?;
    Ok(())
}
