//! Everything the database knows about files.

use std::collections::BTreeMap;

use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::dto::{Media, MediaKind, MediaQuery, MediaState, Size};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{MediaId, ProjectId},
        },
    },
    storage::Storage,
};

pub const PER_PAGE: i64 = 60;
const MOST_IDS: usize = 200;

#[derive(sqlx::FromRow)]
pub struct Row {
    pub project_id: ProjectId,
    pub id: MediaId,
    pub name: String,
    pub file_name: String,
    pub folder: String,
    pub state: MediaState,
    pub problem: Option<String>,
    pub bytes: i64,
    pub kind: Option<MediaKind>,
    pub content_type: Option<String>,
    pub extension: Option<String>,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sizes: Vec<i32>,
    pub descriptions: Json<BTreeMap<String, String>>,
    pub uploaded_at: OffsetDateTime,
    pub uploaded_by: Option<String>,
}

impl Row {
    /// Where the browser puts the file.
    pub fn upload(&self) -> String {
        format!("{}/{}", self.project_id.0, self.id.0)
    }

    pub fn file(&self, width: Option<i32>, extension: &str) -> String {
        let width = width.map(|width| format!("-{width}")).unwrap_or_default();
        format!(
            "{}/{}/{}{width}.{extension}",
            self.project_id.0, self.folder, self.file_name
        )
    }

    /// Every file of it in the public bucket.
    pub fn files(&self) -> Vec<String> {
        let Some(extension) = &self.extension else {
            return Vec::new();
        };
        let sizes = self.sizes.iter().map(|width| Some(*width));
        sizes
            .chain([None])
            .map(|width| self.file(width, extension))
            .collect()
    }

    pub fn shown(self, storage: Option<&Storage>) -> Media {
        let ready = storage.filter(|_| self.state == MediaState::Ready);
        let address = |width| {
            let (storage, extension) = (ready?, self.extension.as_ref()?);
            let base = &storage.settings.media_url;
            Some(format!("{base}/{}", self.file(width, extension)))
        };
        let sizes = self.sizes.iter().filter_map(|width| {
            let url = address(Some(*width))?;
            Some(Size { width: *width, url })
        });
        Media {
            url: address(None),
            sizes: sizes.collect(),
            id: self.id,
            name: self.name,
            state: self.state,
            problem: self.problem,
            bytes: self.bytes,
            kind: self.kind,
            content_type: self.content_type,
            width: self.width,
            height: self.height,
            descriptions: self.descriptions.0,
            uploaded_at: self.uploaded_at,
            uploaded_by: self.uploaded_by,
        }
    }
}

macro_rules! rows {
    ($rest:literal) => {
        concat!(
            "select m.project_id, m.id, m.name, m.file_name, m.folder, m.state, m.problem, m.bytes, m.kind, m.content_type, m.extension,
                    m.width, m.height, m.sizes, m.descriptions, m.uploaded_at, u.name as uploaded_by
             from media m left join actors u on u.id = m.uploaded_by
             where m.project_id = $1 ",
            $rest
        )
    };
}

/// Returns one row more than a page when others follow.
pub async fn list(db: &mut ProjectDb, query: &MediaQuery) -> Result<Vec<Row>, Error> {
    if let Some(ids) = &query.ids {
        let ids: Vec<Uuid> = ids
            .split(',')
            .map(str::parse)
            .collect::<Result<_, _>>()
            .map_err(|_| Error::BadRequest)?;
        if ids.len() > MOST_IDS {
            return Err(Error::BadRequest);
        }
        let rows = sqlx::query_as(rows!(
            "and m.id = any($2) order by m.uploaded_at desc, m.id desc"
        ));
        return Ok(rows.bind(db.project).bind(ids).fetch_all(&mut **db).await?);
    }
    let kinds: Option<Vec<&str>> = query.kinds.as_ref().map(|kinds| kinds.split(',').collect());
    let search = query.q.as_deref().map(str::trim);
    let rows = sqlx::query_as(rows!(
        "and m.state = 'ready' and ($2::text is null or strpos(lower(m.name), lower($2)) > 0)
         and ($3::text[] is null or m.kind = any($3))
         and ($4::uuid is null or (m.uploaded_at, m.id) < (select b.uploaded_at, b.id from media b where b.project_id = $1 and b.id = $4))
         order by m.uploaded_at desc, m.id desc limit $5"
    ));
    Ok(rows
        .bind(db.project)
        .bind(search.filter(|text| !text.is_empty()))
        .bind(kinds)
        .bind(query.after)
        .bind(PER_PAGE + 1)
        .fetch_all(&mut **db)
        .await?)
}

pub async fn read(db: &mut ProjectDb, id: MediaId) -> Result<Option<Row>, Error> {
    let row = sqlx::query_as(rows!("and m.id = $2"));
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Those that websites may show, without what only the Studio may know.
pub async fn delivered(db: &mut ProjectDb, ids: &[Uuid]) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(
        "select project_id, id, name, file_name, folder, state, null::text as problem, bytes, kind, content_type, extension,
                width, height, sizes, descriptions, uploaded_at, null::text as uploaded_by
         from media where project_id = $1 and id = any($2) and state = 'ready'",
    );
    Ok(rows.bind(db.project).bind(ids).fetch_all(&mut **db).await?)
}

/// Like `read`, and nobody else changes it until the transaction ends.
pub async fn hold(db: &mut ProjectDb, id: MediaId) -> Result<Option<Row>, Error> {
    let row = sqlx::query_as(rows!("and m.id = $2 for update of m"));
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// What the project uses of the storage. An upload counts from its start with the size it announced,
/// and one that was refused or never finished until it is tidied away.
pub async fn bytes(db: &mut ProjectDb) -> Result<i64, Error> {
    let bytes = sqlx::query_scalar(
        "select coalesce(sum(bytes + copy_bytes), 0)::bigint from media where project_id = $1",
    );
    Ok(bytes.bind(db.project).fetch_one(&mut **db).await?)
}

/// Everything the project has in the storage, for the day it is erased.
pub async fn all(db: &mut ProjectDb) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(rows!(""));
    Ok(rows.bind(db.project).fetch_all(&mut **db).await?)
}

pub struct New<'a> {
    pub id: MediaId,
    pub name: &'a str,
    pub file_name: &'a str,
    pub folder: &'a str,
    pub bytes: i64,
    pub user: UserId,
}

pub async fn add(db: &mut ProjectDb, new: New<'_>) -> Result<(), Error> {
    sqlx::query(
        "insert into media (project_id, id, name, file_name, folder, bytes, uploaded_by) values ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(db.project)
    .bind(new.id)
    .bind(new.name)
    .bind(new.file_name)
    .bind(new.folder)
    .bind(new.bytes)
    .bind(new.user)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn check(db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    sqlx::query("update media set state = 'checking' where project_id = $1 and id = $2 and state = 'waiting'")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

pub async fn refuse(db: &mut ProjectDb, id: MediaId, problem: &str) -> Result<(), Error> {
    sqlx::query("update media set state = 'refused', problem = $3 where project_id = $1 and id = $2 and state = 'checking'")
        .bind(db.project)
        .bind(id)
        .bind(problem)
        .execute(&mut **db)
        .await?;
    Ok(())
}

pub struct Found {
    pub kind: MediaKind,
    pub content_type: &'static str,
    pub extension: &'static str,
    pub bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub sizes: Vec<i32>,
    /// The smaller copies together.
    pub copy_bytes: i64,
}

/// Returns false when it was deleted in the meantime.
pub async fn accept(db: &mut ProjectDb, id: MediaId, found: &Found) -> Result<bool, Error> {
    let done = sqlx::query(
        "update media set state = 'ready', kind = $3, content_type = $4, extension = $5, bytes = $6, width = $7, height = $8, sizes = $9, copy_bytes = $10
         where project_id = $1 and id = $2 and state = 'checking'",
    )
    .bind(db.project)
    .bind(id)
    .bind(found.kind)
    .bind(found.content_type)
    .bind(found.extension)
    .bind(found.bytes)
    .bind(found.width)
    .bind(found.height)
    .bind(&found.sizes)
    .bind(found.copy_bytes)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

pub async fn change(
    db: &mut ProjectDb,
    id: MediaId,
    name: &str,
    descriptions: &BTreeMap<String, String>,
) -> Result<(), Error> {
    sqlx::query("update media set name = $3, descriptions = $4 where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .bind(name)
        .bind(Json(descriptions))
        .execute(&mut **db)
        .await?;
    Ok(())
}

pub async fn delete(db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    sqlx::query("delete from media where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// The kinds of those that are ready.
pub async fn kinds_of(
    db: &mut ProjectDb,
    ids: &[Uuid],
) -> Result<BTreeMap<Uuid, MediaKind>, Error> {
    let rows: Vec<(Uuid, MediaKind)> = sqlx::query_as(
        "select id, kind from media where project_id = $1 and id = any($2) and state = 'ready'",
    )
    .bind(db.project)
    .bind(ids)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().collect())
}
