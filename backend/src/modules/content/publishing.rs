//! What is live, and in which environment. Scheduled work and people come through the same functions.

use sqlx::types::Json;
use uuid::Uuid;

use super::{
    document::{self, Checked, Problem, Purpose},
    dto::{ContentType, EntryRow, Live},
    entries,
    reviews::{self, Version},
    types,
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{EntryId, EnvironmentId},
        },
        webhooks::{self, dto::Event, store::Data},
        websites::dto::EnvironmentKind,
    },
};

pub async fn live(db: &mut ProjectDb, id: EntryId) -> Result<Vec<Live>, Error> {
    let rows = sqlx::query_as(
        "select v.kind as environment, p.language, p.number, p.published_at, u.name as published_by
         from published_documents p
         join environments v on v.project_id = p.project_id and v.id = p.environment_id
         left join actors u on u.id = p.published_by
         where p.project_id = $1 and p.entry_id = $2
         order by array_position(array['production', 'staging', 'development'], v.kind), p.language",
    );
    Ok(rows.bind(db.project).bind(id).fetch_all(&mut **db).await?)
}

/// Whether websites of this environment get the entry in this language.
/// Staging and development also show what production shows.
async fn is_shown(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entry: EntryId,
    language: &str,
) -> Result<bool, Error> {
    let shown = sqlx::query_scalar(
        "select exists (select 1 from published_documents p
         join environments v on v.project_id = p.project_id and v.id = p.environment_id
         where p.project_id = $1 and p.entry_id = $3 and p.language = $4 and (v.id = $2 or v.kind = 'production'))",
    );
    Ok(shown
        .bind(db.project)
        .bind(environment)
        .bind(entry)
        .bind(language)
        .fetch_one(&mut **db)
        .await?)
}

/// Entries that this one points to and that no website of the environment gets yet.
pub async fn missing(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entry: EntryId,
    language: &str,
) -> Result<Vec<EntryRow>, Error> {
    let ids: Vec<Uuid> = sqlx::query_scalar(
        "select r.target_id from entry_references r
         where r.project_id = $1 and r.entry_id = $3 and r.language = $4 and not exists (
             select 1 from published_documents p join environments v on v.project_id = p.project_id and v.id = p.environment_id
             where p.project_id = r.project_id and p.entry_id = r.target_id and (v.id = $2 or v.kind = 'production'))",
    )
    .bind(db.project)
    .bind(environment)
    .bind(entry)
    .bind(language)
    .fetch_all(&mut **db)
    .await?;
    entries::of_ids(db, &ids).await
}

#[derive(Clone, Copy)]
pub enum Wanted {
    /// The version that the person looked at. It must be the newest one.
    Newest(i32),
    /// The version of a plan. Newer ones may be there by now.
    Exactly(i32),
}

pub struct Publication<'a> {
    pub environment: EnvironmentId,
    pub kind: EnvironmentKind,
    pub entry: EntryId,
    pub language: &'a str,
    pub wanted: Wanted,
    pub user: UserId,
}

pub fn deleted() -> Error {
    Error::Conflict("entry_deleted", "This entry is deleted. Restore it first.")
}

/// Everything that can be asked before the time has come. A plan asks it twice: when it is made, and when it runs.
/// The caller holds the entry, so nobody saves or deletes it meanwhile.
pub async fn check(
    db: &mut ProjectDb,
    of: &ContentType,
    schema: &super::shape::Schema,
    new: &Publication<'_>,
) -> Result<(i32, bool, Checked), Error> {
    let main = types::is_main(db, new.language)
        .await?
        .ok_or_else(|| Error::InvalidFields(vec![("language", "unknown")]))?;
    let exactly = match new.wanted {
        Wanted::Newest(_) => None,
        Wanted::Exactly(number) => Some(number),
    };
    let (number, values) = entries::document(db, new.entry, new.language, exactly)
        .await?
        .ok_or_else(|| Error::InvalidFields(vec![("language", "not_written")]))?;
    if matches!(new.wanted, Wanted::Newest(seen) if seen != number) {
        return Err(Error::Conflict(
            "changed_meanwhile",
            "Someone saved a newer version. Read it before you publish it.",
        ));
    }
    let version = Version {
        entry: new.entry,
        language: new.language,
        number,
    };
    // Other environments are the place to try something out.
    if of.needs_review
        && new.kind == EnvironmentKind::Production
        && !reviews::is_approved(db, &version).await?
    {
        return Err(Error::Conflict(
            "review_needed",
            "Someone else has to approve this version before it goes to production.",
        ));
    }
    let checked = document::check(schema, of, &values, main, Purpose::Publish)
        .map_err(Error::InvalidContent)?;
    Ok((number, main, checked))
}

pub fn main_first() -> Error {
    Error::Conflict(
        "main_language_first",
        "Publish the main language first. It holds the values that every language shares.",
    )
}

pub async fn publish(
    db: &mut ProjectDb,
    of: &ContentType,
    schema: &super::shape::Schema,
    new: Publication<'_>,
) -> Result<(), Error> {
    let (number, main, checked) = check(db, of, schema, &new).await?;
    if !main && !has_main(db, new.environment, new.entry).await? {
        return Err(main_first());
    }

    if let Some((path, slug)) = &checked.slug {
        entries::hold_slug(db, of.id, new.language, slug).await?;
        let taken: bool = sqlx::query_scalar(
            "select exists (select 1 from published_documents where project_id = $1 and environment_id = $2
             and type_id = $3 and language = $4 and slug = $5 and entry_id <> $6)",
        )
        .bind(db.project)
        .bind(new.environment)
        .bind(of.id)
        .bind(new.language)
        .bind(slug)
        .bind(new.entry)
        .fetch_one(&mut **db)
        .await?;
        if taken {
            return Err(Error::InvalidContent(vec![Problem {
                path: path.clone(),
                problem: "taken_live",
            }]));
        }
    }
    let before: Option<Option<String>> = sqlx::query_scalar(
        "select slug from published_documents where project_id = $1 and environment_id = $2 and entry_id = $3 and language = $4",
    )
    .bind(db.project)
    .bind(new.environment)
    .bind(new.entry)
    .bind(new.language)
    .fetch_optional(&mut **db)
    .await?;
    sqlx::query(
        "insert into published_documents (project_id, environment_id, entry_id, language, type_id, number, slug, document, published_by)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9)
         on conflict (project_id, environment_id, entry_id, language) do update
         set number = excluded.number, slug = excluded.slug, document = excluded.document, published_at = now(), published_by = excluded.published_by",
    )
    .bind(db.project)
    .bind(new.environment)
    .bind(new.entry)
    .bind(new.language)
    .bind(of.id)
    .bind(number)
    .bind(checked.slug.as_ref().map(|(_, slug)| slug))
    .bind(Json(&checked.document))
    .bind(new.user)
    .execute(&mut **db)
    .await?;
    sqlx::query(
        "delete from published_media where project_id = $1 and environment_id = $2 and entry_id = $3 and language = $4",
    )
    .bind(db.project)
    .bind(new.environment)
    .bind(new.entry)
    .bind(new.language)
    .execute(&mut **db)
    .await?;
    let files: Vec<Uuid> = checked.media.iter().map(|shown| shown.target).collect();
    sqlx::query(
        "insert into published_media (project_id, environment_id, entry_id, language, media_id)
         select $1, $2, $3, $4, unnest($5::uuid[]) on conflict do nothing",
    )
    .bind(db.project)
    .bind(new.environment)
    .bind(new.entry)
    .bind(new.language)
    .bind(files)
    .execute(&mut **db)
    .await?;
    let slug = checked.slug.as_ref().map(|(_, slug)| slug.as_str());
    let before = before.flatten();
    let data = Data {
        entry: Some(new.entry),
        of: &of.key,
        language: Some(new.language),
        number: Some(number),
        environment: Some(new.kind),
        slug,
        old_slug: before.as_deref().filter(|before| Some(*before) != slug),
        ..Data::default()
    };
    webhooks::store::tell(db, Event::EntryPublished, data).await
}

/// Without the main language there is nothing the others could share, so they go with it.
/// Returns false when nothing was live.
pub async fn unpublish(
    db: &mut ProjectDb,
    of: &ContentType,
    (environment, kind): (EnvironmentId, EnvironmentKind),
    entry: EntryId,
    language: &str,
) -> Result<bool, Error> {
    let gone: Vec<(String, Option<String>)> = sqlx::query_as(
        "delete from published_documents where project_id = $1 and environment_id = $2 and entry_id = $3
         and (language = $4 or exists (select 1 from languages where project_id = $1 and code = $4 and main))
         returning language, slug",
    )
    .bind(db.project)
    .bind(environment)
    .bind(entry)
    .bind(language)
    .fetch_all(&mut **db)
    .await?;
    for (language, slug) in &gone {
        let data = Data {
            entry: Some(entry),
            of: &of.key,
            language: Some(language),
            environment: Some(kind),
            slug: slug.as_deref(),
            ..Data::default()
        };
        webhooks::store::tell(db, Event::EntryUnpublished, data).await?;
    }
    Ok(!gone.is_empty())
}

pub async fn has_main(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entry: EntryId,
) -> Result<bool, Error> {
    let languages = types::languages(db).await?;
    let main = languages.iter().find(|language| language.main);
    let main = &main.ok_or(Error::Internal)?.code;
    is_shown(db, environment, entry, main).await
}
