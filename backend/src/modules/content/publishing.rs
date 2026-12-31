//! What is live, and in which environment. Scheduled work and people come through the same functions.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use sqlx::types::Json;
use uuid::Uuid;

use super::{
    document::{self, Checked, Problem, Purpose},
    dto::{ContentType, EntryRow, Field, Live},
    entries,
    reviews::{self, Version},
    shape::Schema,
    stored::{self, Stored},
    types,
    values::{self, View},
};
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        media,
        projects::{
            access::ProjectDb,
            ids::{EntryId, EnvironmentId, TypeId},
        },
        webhooks::{self, dto::Event, store::Data},
        websites::dto::EnvironmentKind,
    },
};

pub async fn live(db: &mut ProjectDb, id: EntryId) -> Result<Vec<Live>, Error> {
    let rows = sqlx::query_as(
        "select v.kind as environment, p.language, p.number, p.left_out, p.published_at, u.name as published_by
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

/// The newest types, and those that websites of one environment get.
pub struct Types {
    pub newest: Schema,
    /// `None` when they are the same.
    released: Option<Released>,
}

struct Released {
    own: Schema,
    /// The same with the keys of the newest types, so that a problem names a field as editors know it.
    named: Schema,
}

/// The same types with the keys that their fields have in the newest ones.
pub(super) fn with_newest_keys(own: &Schema, newest: &Schema) -> Schema {
    let mut named = own.clone();
    for of in named.0.values_mut() {
        let fields = newest.by_id(of.id).map(|of| &of.fields);
        let names: BTreeMap<String, String> = of
            .fields
            .iter()
            .filter_map(|field| {
                let now = fields?.iter().find(|now| now.id == field.id)?;
                Some((field.key.clone(), now.key.clone()))
            })
            .collect();
        for field in &mut of.fields {
            if let Some(now) = names.get(&field.key) {
                field.key.clone_from(now);
            }
            if let Some(condition) = &mut field.settings.visible_when
                && let Some(now) = names.get(&condition.field)
            {
                condition.field.clone_from(now);
            }
        }
    }
    named
}

impl Released {
    fn new(own: Schema, newest: &Schema) -> Self {
        let named = with_newest_keys(&own, newest);
        Self { own, named }
    }
}

impl Types {
    pub async fn of(
        db: &mut ProjectDb,
        environment: EnvironmentId,
        kind: EnvironmentKind,
    ) -> Result<Self, Error> {
        let newest = types::schema(db).await?;
        if kind == EnvironmentKind::Development {
            return Ok(Self::same(newest));
        }
        let released = types::schema_in(db, environment, kind).await?;
        Ok(Self::after(newest, released))
    }

    /// For development.
    pub fn same(newest: Schema) -> Self {
        Self {
            newest,
            released: None,
        }
    }

    /// For a release that brings its own.
    pub fn after(newest: Schema, released: Schema) -> Self {
        Self {
            released: Some(Released::new(released, &newest)),
            newest,
        }
    }

    pub fn released(&self) -> &Schema {
        let released = self.released.as_ref();
        released.map_or(&self.newest, |released| &released.own)
    }

    fn named(&self) -> &Schema {
        let released = self.released.as_ref();
        released.map_or(&self.newest, |released| &released.named)
    }
}

pub fn not_released() -> Error {
    Error::Conflict(
        "types_not_released",
        "This content type is not released to that environment yet. Release it first.",
    )
}

/// A version in the form that websites of one environment will get.
pub struct Ready {
    pub number: i32,
    pub main: bool,
    /// Its keys are those of the newest types.
    pub checked: Checked,
    pub document: Stored,
    /// Names of fields that are filled in and not released there.
    pub left_out: Vec<String>,
}

/// Holds a version against the types of the environment, not against the newest ones.
pub fn fit(
    types: &Types,
    of: TypeId,
    number: i32,
    mut stored: Stored,
    main: bool,
) -> Result<Ready, Error> {
    let newest = types.newest.by_id(of).ok_or(Error::Internal)?;
    let released = types.named().by_id(of).ok_or_else(not_released)?;
    let mut left_out = Vec::new();
    // As editors see it, for the question who can put a problem right.
    let now = types.released.as_ref();
    let now = now.map(|_| stored.read(&types.newest, newest));
    if types.released.is_some() {
        let mut problems = Vec::new();
        let place = Place {
            path: String::new(),
            left_out: &mut left_out,
            problems: &mut problems,
        };
        leave_out(types, (newest, released), stored.by_slot_mut(), place);
        if !problems.is_empty() {
            return Err(Error::InvalidContent(problems));
        }
    }
    let values = stored.read(types.named(), released);
    match document::check(types.named(), released, &values, main, Purpose::Publish) {
        Ok(checked) => Ok(Ready {
            number,
            main,
            document: Stored::write(types.named(), released, &checked.document),
            checked,
            left_out,
        }),
        Err(mut problems) => {
            // What is fine for the newest types cannot be put right in the entry, only with a release.
            let now = now.as_ref().unwrap_or(&values);
            let own = document::check(&types.newest, newest, now, main, Purpose::Publish);
            let own = own.err().unwrap_or_default();
            for problem in &mut problems {
                if !own.contains(problem) {
                    problem.problem = "not_released";
                    problem.expected = None;
                }
            }
            Err(Error::InvalidContent(problems))
        }
    }
}

/// Where `leave_out` is, and what it found so far.
struct Place<'a> {
    /// With `/` at its end, or empty for the document itself.
    path: String,
    left_out: &'a mut Vec<String>,
    problems: &'a mut Vec<Problem>,
}

/// Takes away the values whose field the environment does not know, also inside components. Both know them by their slots.
/// A value that was written after its field got another kind cannot go there before the type does.
fn leave_out(
    types: &Types,
    (newest, released): (&ContentType, &ContentType),
    values: &mut Map<String, Value>,
    place: Place<'_>,
) {
    let Place {
        path,
        left_out,
        problems,
    } = place;
    fn having<'a>(of: &'a ContentType, slot: &str) -> Option<&'a Field> {
        let mut fields = of.fields.iter();
        fields.find(|field| field.slots().any(|own| own == slot))
    }
    values.retain(|slot, value| {
        let (None, Some(field)) = (having(released, slot), having(newest, slot)) else {
            return true;
        };
        if value.is_null() {
            return false;
        }
        if released.fields.iter().any(|known| known.id == field.id) {
            problems.push(Problem::new(format!("{path}{}", field.key), "not_released"));
        } else if field.active() && !left_out.contains(&field.name) {
            // Nobody misses a field that came and went between two releases.
            left_out.push(field.name.clone());
        }
        false
    });
    for field in &released.fields {
        let allowed = field.shape.components();
        if allowed.is_empty() {
            continue;
        }
        for slot in field.slots() {
            let Some(value) = values.get_mut(slot) else {
                continue;
            };
            let listed = value.is_array();
            let parts = match value {
                Value::Array(parts) => parts.iter_mut().collect(),
                part => vec![part],
            };
            for part in parts {
                let name = stored::component(&allowed, part).unwrap_or_default();
                let (newest, released) = (types.newest.get(name), types.named().get(name));
                let key = part.get("_key").and_then(Value::as_str);
                let below = match key.filter(|_| listed) {
                    Some(key) => format!("{path}{}/{key}/", field.key),
                    None => format!("{path}{}/", field.key),
                };
                let below = Place {
                    path: below,
                    left_out: &mut *left_out,
                    problems: &mut *problems,
                };
                if let (Some(newest), Some(released), Some(part)) =
                    (newest, released, part.as_object_mut())
                {
                    leave_out(types, (newest, released), part, below);
                }
            }
        }
    }
}

/// Other environments are the place to try something out. The newest type decides, so the rule counts at once.
pub fn needs_review(of: &ContentType, kind: EnvironmentKind) -> bool {
    of.needs_review && kind == EnvironmentKind::Production
}

pub fn review_needed() -> Error {
    Error::Conflict(
        "review_needed",
        "Someone else has to approve this version before it goes to production.",
    )
}

/// Everything that can be asked before the time has come. A plan asks it twice: when it is made, and when it runs.
/// The caller holds the entry, so nobody saves or deletes it meanwhile.
pub async fn check(
    db: &mut ProjectDb,
    of: TypeId,
    types: &Types,
    new: &Publication<'_>,
) -> Result<Ready, Error> {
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
    let newest = types.newest.by_id(of).ok_or(Error::Internal)?;
    if needs_review(newest, new.kind) && !reviews::is_approved(db, &version).await? {
        return Err(review_needed());
    }
    let ready = fit(types, of, number, values, main)?;
    let unknown = unknown_files(db, &ready.checked.media).await?;
    if unknown.is_empty() {
        Ok(ready)
    } else {
        Err(Error::InvalidContent(unknown))
    }
}

/// Files that are gone, in the trash, or of a kind that does not fit there.
/// Those that are fine stay out of the trash until the transaction ends.
pub async fn unknown_files(
    db: &mut ProjectDb,
    shown: &[document::Shown],
) -> Result<Vec<Problem>, Error> {
    let mut files: Vec<Uuid> = shown.iter().map(|shown| shown.target).collect();
    files.sort_unstable();
    files.dedup();
    let known = media::store::kinds_of(db, &files).await?;
    let unknown = shown.iter().filter(|shown| {
        !known
            .get(&shown.target)
            .is_some_and(|kind| shown.kinds.contains(kind))
    });
    Ok(unknown
        .map(|shown| Problem::new(shown.path.as_str(), "unknown_file"))
        .collect())
}

pub fn main_first() -> Error {
    Error::Conflict(
        "main_language_first",
        "Publish the main language first. It holds the values that every language shares.",
    )
}

/// Returns the names of the fields that stayed behind.
pub async fn publish(
    db: &mut ProjectDb,
    of: TypeId,
    types: &Types,
    new: Publication<'_>,
) -> Result<Vec<String>, Error> {
    let ready = check(db, of, types, &new).await?;
    if !ready.main && !has_main(db, new.environment, new.entry).await? {
        return Err(main_first());
    }
    if let Some((path, slug)) = &ready.checked.slug {
        entries::hold_slug(db, of, new.language, slug).await?;
        let taken: bool = sqlx::query_scalar(
            "select exists (select 1 from published_documents where project_id = $1 and environment_id = $2
             and type_id = $3 and language = $4 and slug = $5 and entry_id <> $6)",
        )
        .bind(db.project)
        .bind(new.environment)
        .bind(of)
        .bind(new.language)
        .bind(slug)
        .bind(new.entry)
        .fetch_one(&mut **db)
        .await?;
        if taken {
            return Err(Error::InvalidContent(vec![Problem::new(
                path.as_str(),
                "taken_live",
            )]));
        }
    }
    let of = types.newest.by_id(of).ok_or(Error::Internal)?;
    let before: Option<Option<String>> = sqlx::query_scalar(
        "select slug from published_documents where project_id = $1 and environment_id = $2 and entry_id = $3 and language = $4",
    )
    .bind(db.project)
    .bind(new.environment)
    .bind(new.entry)
    .bind(new.language)
    .fetch_optional(&mut **db)
    .await?;
    let views = values::views(db, new.environment, new.kind).await?;
    let before = before.flatten();
    write(db, of, &new, &ready, (before.as_deref(), &views)).await?;
    Ok(ready.left_out)
}

/// Fails with `Error::NeedsMove` while a file is private and has no copy in the public bucket yet.
/// The caller has checked everything, and holds the address. `before` is the one it had until now, and `views` are
/// the environments that find it by its values.
pub(super) async fn write(
    db: &mut ProjectDb,
    of: &ContentType,
    new: &Publication<'_>,
    ready: &Ready,
    (before, views): (Option<&str>, &[View]),
) -> Result<(), Error> {
    let Ready {
        number,
        checked,
        document,
        ..
    } = ready;
    sqlx::query(
        "insert into published_documents (project_id, environment_id, entry_id, language, type_id, number, slug, document, published_by, left_out)
         values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)
         on conflict (project_id, environment_id, entry_id, language) do update
         set number = excluded.number, slug = excluded.slug, document = excluded.document, published_at = now(),
             published_by = excluded.published_by, left_out = excluded.left_out",
    )
    .bind(db.project)
    .bind(new.environment)
    .bind(new.entry)
    .bind(new.language)
    .bind(of.id)
    .bind(number)
    .bind(checked.slug.as_ref().map(|(_, slug)| slug))
    .bind(Json(document))
    .bind(new.user)
    .bind(!ready.left_out.is_empty())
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
    .bind(&files)
    .execute(&mut **db)
    .await?;
    let place = values::Place {
        entry: new.entry,
        language: new.language,
    };
    let copy = (new.environment, of.id);
    let taken = values::keep_copy(db, views, copy, place, (document, ready.main)).await?;
    if !taken.is_empty() {
        let problems = values::problems(of, &taken, "taken_live");
        return Err(Error::InvalidContent(problems));
    }
    // From here on websites show them.
    media::moves::open(db, &files).await?;
    let shared = if !ready.main && of.shares_address() {
        main_address(db, new.environment, new.entry).await?
    } else {
        None
    };
    let slug = checked.slug.as_ref().map(|(_, slug)| slug.as_str());
    let slug = slug.or(shared.as_deref());
    let data = Data {
        entry: Some(new.entry),
        of: &of.key,
        language: Some(new.language),
        number: Some(*number),
        environment: Some(new.kind),
        slug,
        old_slug: before.filter(|before| Some(*before) != slug),
        ..Data::default()
    };
    webhooks::store::tell(db, Event::EntryPublished, data).await
}

/// The address that websites of this environment find the main language by. They also get what is only in production.
async fn main_address(
    db: &mut ProjectDb,
    environment: EnvironmentId,
    entry: EntryId,
) -> Result<Option<String>, Error> {
    let slug: Option<Option<String>> = sqlx::query_scalar(
        "select p.slug from published_documents p
         join languages l on l.project_id = p.project_id and l.code = p.language and l.main
         join environments v on v.project_id = p.project_id and v.id = p.environment_id
         where p.project_id = $1 and p.entry_id = $3 and (v.id = $2 or v.kind = 'production')
         order by p.published_at desc, p.environment_id desc limit 1",
    )
    .bind(db.project)
    .bind(environment)
    .bind(entry)
    .fetch_optional(&mut **db)
    .await?;
    Ok(slug.flatten())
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
    let shared = if of.shares_address() {
        main_address(db, environment, entry).await?
    } else {
        None
    };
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
            slug: slug.as_deref().or(shared.as_deref()),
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
