//! Whether somebody else looked at a version before websites show it.

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{access::ProjectDb, ids::EntryId},
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema, sqlx::Type)]
#[serde(rename_all = "snake_case")]
#[sqlx(type_name = "text", rename_all = "snake_case")]
pub enum ReviewState {
    Asked,
    Approved,
    ChangesWanted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Approved,
    ChangesWanted,
}

impl Decision {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Approved => "approved",
            Self::ChangesWanted => "changes_wanted",
        }
    }
}

/// About the newest version of one language. A newer version needs a new review.
#[derive(Serialize, ToSchema, sqlx::FromRow)]
pub struct Review {
    #[schema(example = "en")]
    pub language: String,
    pub number: i32,
    pub state: ReviewState,
    /// From the person who asked.
    pub note: String,
    pub asked_by: Option<String>,
    #[serde(with = "time::serde::rfc3339")]
    #[schema(value_type = String, format = DateTime)]
    pub asked_at: OffsetDateTime,
    /// From the person who decided.
    pub answer: String,
    pub decided_by: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub decided_at: Option<OffsetDateTime>,
    /// It was approved, and then a field got another kind. The approval no longer counts.
    pub ended: bool,
}

/// Entries of these types whose newest version is approved.
pub async fn approved(db: &mut ProjectDb, types: &[Uuid]) -> Result<i64, Error> {
    let count = sqlx::query_scalar(
        "select count(distinct r.entry_id) from reviews r
         join entry_languages l on l.project_id = r.project_id and l.entry_id = r.entry_id and l.language = r.language and l.number = r.number
         join entries e on e.project_id = l.project_id and e.id = l.entry_id and e.deleted_at is null
         join content_types t on t.project_id = l.project_id and t.id = l.type_id and t.values_changed_in = r.values_changed_in
         where r.project_id = $1 and r.state = 'approved' and l.type_id = any ($2)",
    );
    Ok(count
        .bind(db.project)
        .bind(types)
        .fetch_one(&mut **db)
        .await?)
}

pub async fn of(db: &mut ProjectDb, entry: EntryId) -> Result<Vec<Review>, Error> {
    let reviews = sqlx::query_as(
        "select r.language, r.number, r.state, r.note, a.name as asked_by, r.asked_at, r.answer, d.name as decided_by, r.decided_at,
                r.state = 'approved' and r.values_changed_in <> t.values_changed_in as ended
         from reviews r
         join entry_languages l on l.project_id = r.project_id and l.entry_id = r.entry_id and l.language = r.language and l.number = r.number
         join content_types t on t.project_id = l.project_id and t.id = l.type_id
         left join actors a on a.id = r.asked_by left join actors d on d.id = r.decided_by
         where r.project_id = $1 and r.entry_id = $2 order by r.language",
    );
    Ok(reviews
        .bind(db.project)
        .bind(entry)
        .fetch_all(&mut **db)
        .await?)
}

pub struct Version<'a> {
    pub entry: EntryId,
    pub language: &'a str,
    pub number: i32,
}

/// Asking twice changes nothing. Asking after "changes wanted", or after an approval that ended, opens the question again.
/// Returns false when nothing changed.
pub async fn ask(
    db: &mut ProjectDb,
    version: &Version<'_>,
    note: &str,
    by: UserId,
) -> Result<bool, Error> {
    let asked = sqlx::query(
        "insert into reviews (project_id, entry_id, language, number, note, asked_by) values ($1, $2, $3, $4, $5, $6)
         on conflict (project_id, entry_id, language, number) do update
         set state = 'asked', note = excluded.note, asked_by = excluded.asked_by, asked_at = now(),
             decided_by = null, decided_at = null, answer = ''
         where reviews.state = 'changes_wanted' or (reviews.state = 'approved' and reviews.values_changed_in <> (
             select t.values_changed_in from entries e join content_types t on t.project_id = e.project_id and t.id = e.type_id
             where e.project_id = $1 and e.id = $2))",
    )
    .bind(db.project)
    .bind(version.entry)
    .bind(version.language)
    .bind(version.number)
    .bind(note)
    .bind(by)
    .execute(&mut **db)
    .await?;
    Ok(asked.rows_affected() == 1)
}

/// Also without a question before it, for somebody who just reads and agrees.
pub async fn decide(
    db: &mut ProjectDb,
    version: &Version<'_>,
    decision: Decision,
    answer: &str,
    by: UserId,
) -> Result<(), Error> {
    sqlx::query(
        "insert into reviews (project_id, entry_id, language, number, state, asked_by, decided_by, decided_at, answer, values_changed_in)
         select $1, $2, $3, $4, $5, $6, $6, now(), $7, t.values_changed_in
         from entries e join content_types t on t.project_id = e.project_id and t.id = e.type_id where e.project_id = $1 and e.id = $2
         on conflict (project_id, entry_id, language, number) do update
         set state = excluded.state, decided_by = excluded.decided_by, decided_at = now(), answer = excluded.answer,
             values_changed_in = excluded.values_changed_in",
    )
    .bind(db.project)
    .bind(version.entry)
    .bind(version.language)
    .bind(version.number)
    .bind(decision.name())
    .bind(by)
    .bind(answer)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Whether this person wrote the version, alone or through an app whose token they made.
pub async fn wrote(db: &mut ProjectDb, version: &Version<'_>, who: UserId) -> Result<bool, Error> {
    let wrote = sqlx::query_scalar(
        "select exists (select 1 from entry_versions v left join apps a on a.project_id = v.project_id and a.id = v.saved_by
         where v.project_id = $1 and v.entry_id = $2 and v.language = $3 and v.number = $4 and (v.saved_by = $5 or a.created_by = $5))",
    );
    Ok(wrote
        .bind(db.project)
        .bind(version.entry)
        .bind(version.language)
        .bind(version.number)
        .bind(who)
        .fetch_one(&mut **db)
        .await?)
}

pub async fn is_approved(db: &mut ProjectDb, version: &Version<'_>) -> Result<bool, Error> {
    let approved = sqlx::query_scalar(
        "select exists (select 1 from reviews r
             join entries e on e.project_id = r.project_id and e.id = r.entry_id
             join content_types t on t.project_id = e.project_id and t.id = e.type_id
             where r.project_id = $1 and r.entry_id = $2 and r.language = $3 and r.number = $4
             and r.state = 'approved' and r.values_changed_in = t.values_changed_in)",
    );
    Ok(approved
        .bind(db.project)
        .bind(version.entry)
        .bind(version.language)
        .bind(version.number)
        .fetch_one(&mut **db)
        .await?)
}
