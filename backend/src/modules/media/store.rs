//! Everything the database knows about files.

use std::collections::BTreeMap;

use sqlx::types::Json;
use time::OffsetDateTime;
use uuid::Uuid;

use super::dto::{
    Media, MediaCounts, MediaKind, MediaQuery, MediaSort, MediaState, Size, Tag, Visibility,
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{
            access::ProjectDb,
            ids::{FolderId, MediaId, ProjectId},
        },
        websites::dto::EnvironmentKind,
    },
    storage::{Bucket, Storage},
};

pub const PER_PAGE: i64 = 60;
const MOST_IDS: usize = 200;
/// Still pictures of videos are always written as JPEG.
pub const POSTER: (&str, &str) = ("-poster.jpg", "image/jpeg");

/// One file and its smaller copies, as they lie in a bucket.
#[derive(Clone, sqlx::FromRow)]
pub struct Stored {
    pub project_id: ProjectId,
    pub visibility: Visibility,
    pub file_name: String,
    /// Random, and new each time the file goes to the other bucket. So an address that is closed never opens again.
    pub folder: String,
    pub extension: Option<String>,
    pub content_type: Option<String>,
    pub kind: Option<MediaKind>,
    pub sizes: Vec<i32>,
    pub poster: bool,
}

impl Stored {
    pub const fn bucket(&self) -> Bucket {
        match self.visibility {
            Visibility::Private => Bucket::Private,
            Visibility::Public => Bucket::Public,
        }
    }

    pub fn file(&self, width: Option<i32>, extension: &str) -> String {
        let width = width.map(|width| format!("-{width}")).unwrap_or_default();
        format!(
            "{}/{}/{}{width}.{extension}",
            self.project_id.0, self.folder, self.file_name
        )
    }

    pub fn poster_file(&self) -> String {
        format!(
            "{}/{}/{}{}",
            self.project_id.0, self.folder, self.file_name, POSTER.0
        )
    }

    /// Every file of it in its bucket, with what it is.
    pub fn files(&self) -> Vec<(String, String)> {
        let (Some(extension), Some(content_type)) = (&self.extension, &self.content_type) else {
            return Vec::new();
        };
        let mut files: Vec<_> = self
            .sizes
            .iter()
            .map(|width| Some(*width))
            .chain([None])
            .map(|width| (self.file(width, extension), content_type.clone()))
            .collect();
        if self.poster {
            files.push((self.poster_file(), POSTER.1.to_owned()));
        }
        files
    }
}

#[derive(sqlx::FromRow)]
pub struct Row {
    #[sqlx(flatten)]
    pub stored: Stored,
    pub id: MediaId,
    pub name: String,
    pub state: MediaState,
    pub problem: Option<String>,
    pub bytes: i64,
    pub width: Option<i32>,
    pub height: Option<i32>,
    pub seconds: Option<i32>,
    pub descriptions: Json<BTreeMap<String, String>>,
    pub captions: Json<BTreeMap<String, String>>,
    pub note: String,
    pub tags: Vec<String>,
    pub revision: i32,
    pub sha256: Option<String>,
    pub scanned_at: Option<OffsetDateTime>,
    pub waits_since: Option<OffsetDateTime>,
    pub folder_id: Option<FolderId>,
    pub replaces: Option<MediaId>,
    pub upload_id: Option<String>,
    pub uploaded_at: OffsetDateTime,
    pub uploaded_by: Option<String>,
    pub deleted_at: Option<OffsetDateTime>,
    pub erase_at: Option<OffsetDateTime>,
}

impl Row {
    /// Where the browser puts the file.
    pub fn upload(&self) -> String {
        format!("{}/{}", self.stored.project_id.0, self.id.0)
    }

    /// The name with the ending that fits the content, for saving it on a computer.
    pub fn save_as(&self) -> String {
        let extension = self.stored.extension.as_deref().unwrap_or_default();
        let name: String = self
            .name
            .chars()
            .map(|letter| match letter {
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
                letter => letter,
            })
            .collect();
        let name = name.trim_start_matches('.');
        let end = name.rsplit_once('.').map(|(_, end)| end.to_lowercase());
        let end = end.map(|end| if end == "jpeg" { "jpg".into() } else { end });
        if end.as_deref() == Some(extension) || extension.is_empty() {
            name.to_owned()
        } else {
            format!("{name}.{extension}")
        }
    }

    /// Whether somebody may choose it, open it and change it.
    pub fn is_usable(&self) -> bool {
        self.state == MediaState::Ready && self.deleted_at.is_none() && self.replaces.is_none()
    }

    pub fn shown(self, storage: Option<&Storage>) -> Media {
        let ready = storage.filter(|_| self.state == MediaState::Ready);
        let stored = &self.stored;
        let address = |key: &str| Some(ready?.read_address(stored.bucket(), key, None));
        let file = |width| address(&stored.file(width, stored.extension.as_deref()?));
        let sizes = stored.sizes.iter().filter_map(|width| {
            let url = file(Some(*width))?;
            Some(Size { width: *width, url })
        });
        Media {
            url: file(None),
            sizes: sizes.collect(),
            poster: stored
                .poster
                .then(|| address(&stored.poster_file()))
                .flatten(),
            visibility: stored.visibility,
            id: self.id,
            name: self.name,
            state: self.state,
            problem: self.problem,
            bytes: self.bytes,
            kind: self.stored.kind,
            content_type: self.stored.content_type,
            width: self.width,
            height: self.height,
            seconds: self.seconds,
            descriptions: self.descriptions.0,
            captions: self.captions.0,
            note: self.note,
            tags: self.tags,
            folder: self.folder_id,
            revision: self.revision,
            checksum: self.sha256,
            scanned_at: self.scanned_at,
            waits_for_scanner: self.waits_since.is_some(),
            uploaded_at: self.uploaded_at,
            uploaded_by: self.uploaded_by,
            deleted_at: self.deleted_at,
            erase_at: self.erase_at,
        }
    }
}

macro_rules! rows {
    ($($rest:literal),+) => {
        concat!(
            "select m.project_id, m.id, m.name, m.visibility, m.file_name, m.folder, m.state, m.problem, m.bytes, m.kind, m.content_type, m.extension,
                    m.width, m.height, m.sizes, m.poster, m.seconds, m.descriptions, m.captions, m.note, m.tags, m.revision, m.sha256, m.scanned_at,
                    m.waits_since, m.folder_id, m.replaces, m.upload_id, m.uploaded_at, u.name as uploaded_by, m.deleted_at, m.erase_at
             from media m left join actors u on u.id = m.uploaded_by
             where m.project_id = $1 ",
            $($rest),+
        )
    };
}

macro_rules! chosen {
    ($rest:literal) => {
        rows!(
            "and m.state = 'ready' and m.deleted_at is null and m.replaces is null
             and ($2::text is null or strpos(lower(m.name), lower($2)) > 0)
             and ($3::text[] is null or m.kind = any($3))
             and ($4::uuid is null or m.folder_id = $4) and (not $5 or m.folder_id is null)
             and ($6::text is null or $6 = any(m.tags)) and ($7::text is null or m.visibility = $7) ",
            $rest
        )
    };
}

/// Returns one row more than a page when others follow.
pub async fn list(db: &mut ProjectDb, query: &MediaQuery) -> Result<Vec<Row>, Error> {
    if let Some(ids) = &query.ids {
        return some(db, &ids_of(ids, MOST_IDS)?).await;
    }
    let search = query.q.as_deref().map(str::trim);
    let search = search.filter(|text| !text.is_empty());
    if query.trash {
        let rows = sqlx::query_as(rows!(
            "and m.deleted_at is not null and ($2::text is null or strpos(lower(m.name), lower($2)) > 0)
             and ($3::uuid is null or (m.deleted_at, m.id) < (select b.deleted_at, b.id from media b where b.project_id = $1 and b.id = $3))
             order by m.deleted_at desc, m.id desc limit $4"
        ));
        return Ok(rows
            .bind(db.project)
            .bind(search)
            .bind(query.after)
            .bind(PER_PAGE + 1)
            .fetch_all(&mut **db)
            .await?);
    }
    let kinds: Option<Vec<&str>> = query.kinds.as_ref().map(|kinds| kinds.split(',').collect());
    let rows = sqlx::query_as(match query.sort {
        MediaSort::Newest => chosen!(
            "and ($8::uuid is null or (m.uploaded_at, m.id) < (select b.uploaded_at, b.id from media b where b.project_id = $1 and b.id = $8))
             order by m.uploaded_at desc, m.id desc limit $9"
        ),
        MediaSort::Name => chosen!(
            "and ($8::uuid is null or (lower(m.name), m.id) > (select lower(b.name), b.id from media b where b.project_id = $1 and b.id = $8))
             order by lower(m.name), m.id limit $9"
        ),
        MediaSort::Largest => chosen!(
            "and ($8::uuid is null or (m.bytes, m.id) < (select b.bytes, b.id from media b where b.project_id = $1 and b.id = $8))
             order by m.bytes desc, m.id desc limit $9"
        ),
    });
    Ok(rows
        .bind(db.project)
        .bind(search)
        .bind(kinds)
        .bind(query.folder)
        .bind(query.unfiled)
        .bind(query.tag.as_deref().map(str::to_lowercase))
        .bind(query.visibility)
        .bind(query.after)
        .bind(PER_PAGE + 1)
        .fetch_all(&mut **db)
        .await?)
}

/// IDs with commas between them.
pub fn ids_of(text: &str, most: usize) -> Result<Vec<Uuid>, Error> {
    let ids: Vec<Uuid> = text
        .split(',')
        .take(most + 1)
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| Error::BadRequest)?;
    (ids.len() <= most).then_some(ids).ok_or(Error::BadRequest)
}

/// In any state, the newest first.
pub async fn some(db: &mut ProjectDb, ids: &[Uuid]) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(rows!(
        "and m.id = any($2) order by m.uploaded_at desc, m.id desc"
    ));
    Ok(rows.bind(db.project).bind(ids).fetch_all(&mut **db).await?)
}

pub async fn counts(db: &mut ProjectDb) -> Result<MediaCounts, Error> {
    let counts = sqlx::query_as(
        "select count(*) filter (where listed) as \"all\",
                count(*) filter (where listed and kind = 'image') as image,
                count(*) filter (where listed and kind = 'video') as video,
                count(*) filter (where listed and kind = 'audio') as audio,
                count(*) filter (where listed and kind = 'file') as file,
                count(*) filter (where listed and folder_id is null) as unfiled,
                count(*) filter (where deleted_at is not null) as trash
         from (select kind, folder_id, deleted_at, state = 'ready' and deleted_at is null and replaces is null as listed
               from media where project_id = $1) m",
    );
    Ok(counts.bind(db.project).fetch_one(&mut **db).await?)
}

/// The most used ones first.
pub async fn tags(db: &mut ProjectDb) -> Result<Vec<Tag>, Error> {
    let tags = sqlx::query_as(
        "select tag as name, count(*) as files from media, unnest(tags) tag
         where project_id = $1 and state = 'ready' and deleted_at is null and replaces is null
         group by tag order by count(*) desc, tag limit 200",
    );
    Ok(tags.bind(db.project).fetch_all(&mut **db).await?)
}

pub async fn read(db: &mut ProjectDb, id: MediaId) -> Result<Option<Row>, Error> {
    let row = sqlx::query_as(rows!("and m.id = $2"));
    Ok(row
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Those that websites may show, without what only the Studio may know. Only drafts show private ones.
pub async fn delivered(db: &mut ProjectDb, ids: &[Uuid], drafts: bool) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(
        "select project_id, id, name, visibility, file_name, folder, state, null::text as problem, bytes, kind, content_type, extension,
                width, height, sizes, poster, seconds, descriptions, captions, '' as note, '{}'::text[] as tags, 1 as revision,
                null::text as sha256, null::timestamptz as scanned_at, null::timestamptz as waits_since, null::uuid as folder_id,
                null::uuid as replaces, null::text as upload_id, uploaded_at, null::text as uploaded_by,
                null::timestamptz as deleted_at, null::timestamptz as erase_at
         from media where project_id = $1 and id = any($2) and state = 'ready' and deleted_at is null and replaces is null
           and ($3 or visibility = 'public')",
    );
    Ok(rows
        .bind(db.project)
        .bind(ids)
        .bind(drafts)
        .fetch_all(&mut **db)
        .await?)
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

/// The same for several, always in the same order, so two requests never wait for each other.
pub async fn hold_some(db: &mut ProjectDb, ids: &[Uuid]) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(rows!("and m.id = any($2) order by m.id for update of m"));
    Ok(rows.bind(db.project).bind(ids).fetch_all(&mut **db).await?)
}

/// What the project uses of the storage, with earlier versions and the trash. An upload counts from its start with the size it announced,
/// and one that was refused or never finished until it is tidied away.
pub async fn bytes(db: &mut ProjectDb) -> Result<i64, Error> {
    let bytes = sqlx::query_scalar(
        "select ((select coalesce(sum(bytes + copy_bytes), 0) from media where project_id = $1)
               + (select coalesce(sum(bytes + copy_bytes), 0) from media_versions where project_id = $1))::bigint",
    );
    Ok(bytes.bind(db.project).fetch_one(&mut **db).await?)
}

/// Everything the project has in the storage, for the day it is erased.
pub async fn all(db: &mut ProjectDb) -> Result<Vec<Stored>, Error> {
    let rows = sqlx::query_as(
        "select project_id, visibility, file_name, folder, extension, content_type, kind, sizes, poster from media where project_id = $1
         union all
         select project_id, visibility, file_name, folder, extension, content_type, kind, sizes, poster from media_versions where project_id = $1",
    );
    Ok(rows.bind(db.project).fetch_all(&mut **db).await?)
}

pub struct New<'a> {
    pub id: MediaId,
    pub name: &'a str,
    pub file_name: &'a str,
    pub folder: &'a str,
    pub bytes: i64,
    pub user: UserId,
    pub folder_id: Option<FolderId>,
    pub replaces: Option<MediaId>,
}

pub async fn add(db: &mut ProjectDb, new: New<'_>) -> Result<(), Error> {
    sqlx::query(
        "insert into media (project_id, id, name, file_name, folder, bytes, uploaded_by, folder_id, replaces) values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(db.project)
    .bind(new.id)
    .bind(new.name)
    .bind(new.file_name)
    .bind(new.folder)
    .bind(new.bytes)
    .bind(new.user)
    .bind(new.folder_id)
    .bind(new.replaces)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// The storage's name for an upload in parts.
pub async fn in_parts(db: &mut ProjectDb, id: MediaId, upload: &str) -> Result<(), Error> {
    sqlx::query(
        "update media set upload_id = $3 where project_id = $1 and id = $2 and state = 'waiting'",
    )
    .bind(db.project)
    .bind(id)
    .bind(upload)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// The scanner does not answer, so the file stays as it is. Returns since when, and nothing when it is gone.
pub async fn wait_for_scanner(
    db: &mut ProjectDb,
    id: MediaId,
) -> Result<Option<OffsetDateTime>, Error> {
    let since = sqlx::query_scalar(
        "update media set waits_since = coalesce(waits_since, now())
         where project_id = $1 and id = $2 and state in ('checking', 'ready') and deleted_at is null
         returning waits_since",
    );
    Ok(since
        .bind(db.project)
        .bind(id)
        .fetch_optional(&mut **db)
        .await?)
}

/// Nobody looks at it any more, because the scanner was turned off.
pub async fn stop_waiting(db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    sqlx::query(
        "update media set waits_since = null where project_id = $1 and id = $2 and state = 'ready'",
    )
    .bind(db.project)
    .bind(id)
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
    sqlx::query("update media set state = 'refused', problem = $3, waits_since = null where project_id = $1 and id = $2 and state = 'checking'")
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
    /// The smaller copies together, and the still picture of a video.
    pub copy_bytes: i64,
    pub seconds: Option<i32>,
    pub poster: bool,
    pub sha256: String,
    pub scanned: bool,
}

/// Returns false when it was deleted in the meantime.
/// The files lie in the private bucket now. An upload from before there was one still says that it is public.
pub async fn accept(db: &mut ProjectDb, id: MediaId, found: &Found) -> Result<bool, Error> {
    let done = sqlx::query(
        "update media set state = 'ready', visibility = 'private', kind = $3, content_type = $4, extension = $5, bytes = $6, width = $7, height = $8, sizes = $9, copy_bytes = $10,
             seconds = $11, poster = $12, sha256 = $13, scanned_at = case when $14 then now() end, waits_since = null, upload_id = null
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
    .bind(found.seconds)
    .bind(found.poster)
    .bind(&found.sha256)
    .bind(found.scanned)
    .execute(&mut **db)
    .await?;
    Ok(done.rows_affected() == 1)
}

/// What can be told about a file. `None` leaves it as it is.
pub struct Words<'a> {
    pub name: &'a str,
    pub descriptions: &'a BTreeMap<String, String>,
    pub captions: Option<&'a BTreeMap<String, String>>,
    pub note: Option<&'a str>,
    pub tags: Option<&'a [String]>,
}

pub async fn change(db: &mut ProjectDb, id: MediaId, new: Words<'_>) -> Result<(), Error> {
    sqlx::query(
        "update media set name = $3, descriptions = $4, captions = coalesce($5, captions), note = coalesce($6, note),
             tags = coalesce($7, tags), revision = revision + 1
         where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(new.name)
    .bind(Json(new.descriptions))
    .bind(new.captions.map(Json))
    .bind(new.note)
    .bind(new.tags)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn set_tags(db: &mut ProjectDb, id: MediaId, tags: &[String]) -> Result<(), Error> {
    sqlx::query(
        "update media set tags = $3, revision = revision + 1 where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(tags)
    .execute(&mut **db)
    .await?;
    Ok(())
}

pub async fn move_to(
    db: &mut ProjectDb,
    ids: &[Uuid],
    folder: Option<FolderId>,
) -> Result<(), Error> {
    sqlx::query("update media set folder_id = $3 where project_id = $1 and id = any($2)")
        .bind(db.project)
        .bind(ids)
        .bind(folder)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// Returns when it will be erased.
pub async fn into_trash(
    db: &mut ProjectDb,
    id: MediaId,
    who: Option<UserId>,
) -> Result<OffsetDateTime, Error> {
    let at = sqlx::query_scalar(
        "update media set deleted_at = now(), deleted_by = $3, erase_at = now() + interval '30 days', waits_since = null
         where project_id = $1 and id = $2 returning erase_at",
    );
    Ok(at
        .bind(db.project)
        .bind(id)
        .bind(who)
        .fetch_one(&mut **db)
        .await?)
}

pub async fn out_of_trash(db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    sqlx::query("update media set deleted_at = null, deleted_by = null, erase_at = null where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// The scanner looked again. `false` for a file that holds something harmful: from here on nobody gets it any more.
pub async fn scanned(db: &mut ProjectDb, id: MediaId, clean: bool) -> Result<(), Error> {
    sqlx::query(if clean {
        "update media set scanned_at = now(), waits_since = null where project_id = $1 and id = $2 and state = 'ready'"
    } else {
        "update media set state = 'refused', problem = 'infected', waits_since = null where project_id = $1 and id = $2 and state = 'ready'"
    })
    .bind(db.project)
    .bind(id)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// Where websites get entries that show this file.
pub async fn live_in(db: &mut ProjectDb, id: MediaId) -> Result<Vec<EnvironmentKind>, Error> {
    let kinds = sqlx::query_scalar(
        "select distinct e.kind from published_media p join environments e on e.project_id = p.project_id and e.id = p.environment_id
         where p.project_id = $1 and p.media_id = $2 order by e.kind",
    );
    Ok(kinds.bind(db.project).bind(id).fetch_all(&mut **db).await?)
}

/// New content that somebody uploaded for this file and did not use yet.
pub async fn meant_for(db: &mut ProjectDb, id: MediaId) -> Result<Vec<Row>, Error> {
    let rows = sqlx::query_as(rows!("and m.replaces = $2 order by m.id for update of m"));
    Ok(rows.bind(db.project).bind(id).fetch_all(&mut **db).await?)
}

pub async fn delete(db: &mut ProjectDb, id: MediaId) -> Result<(), Error> {
    sqlx::query("delete from media where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

/// The kinds of those that can be used. Nobody moves them to the trash until the transaction ends.
pub async fn kinds_of(
    db: &mut ProjectDb,
    ids: &[Uuid],
) -> Result<BTreeMap<Uuid, MediaKind>, Error> {
    let rows: Vec<(Uuid, MediaKind)> = sqlx::query_as(
        "select id, kind from media where project_id = $1 and id = any($2) and state = 'ready' and deleted_at is null and replaces is null
         order by id for key share",
    )
    .bind(db.project)
    .bind(ids)
    .fetch_all(&mut **db)
    .await?;
    Ok(rows.into_iter().collect())
}
