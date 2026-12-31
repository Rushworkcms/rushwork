//! What is true for a whole project. Each group is one JSON value with a fixed shape, and never holds a secret.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sqlx::types::Json;
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{access::ProjectDb, ids::MediaId};
use crate::{
    error::Error,
    form::Form,
    modules::{
        auth::domain::{fields, ids::UserId},
        content::{self, handlers::sentence},
        media::{self, dto::MediaKind},
    },
};

const TITLE: &str = "{title}";

/// Used where a page of a website has no text of its own.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct WebsiteDefaults {
    /// Empty until someone saves one. The name of the project is never shown to visitors.
    #[schema(example = "Example site")]
    pub name: String,
    /// Has `{title}` in it once, for the title of the page.
    #[schema(example = "{title} | Example site")]
    pub title_pattern: String,
    /// By language, at most 160 characters each.
    #[serde(default)]
    pub descriptions: BTreeMap<String, String>,
    /// Shown when someone shares a page that has no picture.
    #[serde(default)]
    pub share_picture: Option<MediaId>,
    /// Whether search engines may list production. The other environments always say no.
    pub search_engines: bool,
}

impl Default for WebsiteDefaults {
    fn default() -> Self {
        Self {
            name: String::new(),
            title_pattern: TITLE.to_owned(),
            descriptions: BTreeMap::new(),
            share_picture: None,
            search_engines: true,
        }
    }
}

/// What new content starts with.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContentDefaults {
    /// Whether new content types need an approval before production.
    pub needs_review: bool,
}

/// One group, and when it was saved.
#[derive(Default, Serialize, ToSchema)]
pub struct Saved<T> {
    pub value: T,
    /// Missing while nobody has saved it. Then `value` is what counts until somebody does.
    #[serde(with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub changed_at: Option<OffsetDateTime>,
}

#[derive(Serialize, ToSchema)]
pub struct Settings {
    pub website: Saved<WebsiteDefaults>,
    pub content: Saved<ContentDefaults>,
}

#[derive(Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Change<T> {
    pub value: T,
    /// The `changed_at` that you read, or nothing if there was none. Somebody else's change is never overwritten unseen.
    #[serde(default, with = "time::serde::rfc3339::option")]
    #[schema(value_type = Option<String>, format = DateTime)]
    pub changed_at: Option<OffsetDateTime>,
}

/// A group that is missing stays as it is.
#[derive(Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ChangeSettings {
    pub website: Option<Change<WebsiteDefaults>>,
    pub content: Option<Change<ContentDefaults>>,
}

#[derive(Clone, Copy)]
enum Section {
    Website,
    Content,
}

impl Section {
    const fn name(self) -> &'static str {
        match self {
            Self::Website => "website",
            Self::Content => "content",
        }
    }
}

async fn value<T>(db: &mut ProjectDb, section: Section) -> Result<T, Error>
where
    T: Default + DeserializeOwned + Send + Unpin + 'static,
{
    let value: Option<Json<T>> = sqlx::query_scalar(
        "select value from project_settings where project_id = $1 and section = $2",
    )
    .bind(db.project)
    .bind(section.name())
    .fetch_optional(&mut **db)
    .await?;
    Ok(value.map(|Json(value)| value).unwrap_or_default())
}

async fn saved<T>(db: &mut ProjectDb, section: Section) -> Result<Saved<T>, Error>
where
    T: Default + DeserializeOwned + Send + Unpin + 'static,
{
    let row: Option<(Json<T>, OffsetDateTime)> = sqlx::query_as(
        "select value, changed_at from project_settings where project_id = $1 and section = $2",
    )
    .bind(db.project)
    .bind(section.name())
    .fetch_optional(&mut **db)
    .await?;
    Ok(row.map_or_else(Saved::default, |(Json(value), at)| Saved {
        value,
        changed_at: Some(at),
    }))
}

/// Also for the delivery role, which sees this group only.
pub async fn website(db: &mut ProjectDb) -> Result<WebsiteDefaults, Error> {
    value(db, Section::Website).await
}

pub async fn content(db: &mut ProjectDb) -> Result<ContentDefaults, Error> {
    value(db, Section::Content).await
}

pub async fn all(db: &mut ProjectDb) -> Result<Settings, Error> {
    let mut website: Saved<WebsiteDefaults> = saved(db, Section::Website).await?;
    // Texts in a language that was removed since stay hidden.
    let known = content::types::languages(db).await?;
    website
        .value
        .descriptions
        .retain(|code, _| known.iter().any(|language| language.code == *code));
    Ok(Settings {
        website,
        content: saved(db, Section::Content).await?,
    })
}

fn title_pattern(text: &str) -> Result<String, &'static str> {
    let text = fields::name(text)?;
    let around: Vec<_> = text.split(TITLE).collect();
    // Another name in braces would stand on the website as it is.
    if around.len() != 2 || around.concat().contains(['{', '}']) {
        return Err("title_missing");
    }
    Ok(text)
}

async fn descriptions(
    db: &mut ProjectDb,
    given: &BTreeMap<String, String>,
) -> Result<Result<BTreeMap<String, String>, &'static str>, Error> {
    let known = content::types::languages(db).await?;
    if !given
        .keys()
        .all(|code| known.iter().any(|language| language.code == *code))
    {
        return Ok(Err("unknown_language"));
    }
    let texts = given
        .iter()
        .map(|(code, text)| Ok((code.clone(), sentence(text)?)));
    let texts: Result<BTreeMap<_, _>, _> = texts.collect();
    Ok(texts.map(|mut texts| {
        texts.retain(|_, text| !text.is_empty());
        texts
    }))
}

/// The picture stays held until the transaction ends, so nobody deletes it in between.
async fn picture(db: &mut ProjectDb, id: MediaId) -> Result<Result<MediaId, &'static str>, Error> {
    media::store::hold(db, id).await?;
    let kinds = media::store::kinds_of(db, &[id.0]).await?;
    let is_one = kinds.get(&id.0) == Some(&MediaKind::Image);
    if !is_one {
        return Ok(Err("not_a_picture"));
    }
    // Everyone who gets a link to a page sees it.
    media::moves::open(db, &[id.0]).await?;
    Ok(Ok(id))
}

pub async fn check_website(
    db: &mut ProjectDb,
    input: WebsiteDefaults,
) -> Result<WebsiteDefaults, Error> {
    let texts = descriptions(db, &input.descriptions).await?;
    let picture = match input.share_picture {
        Some(id) => picture(db, id).await?.map(Some),
        None => Ok(None),
    };
    let mut form = Form::default();
    let name = form.read("name", fields::name(&input.name));
    let title_pattern = form.read("title_pattern", title_pattern(&input.title_pattern));
    let descriptions = form.read("descriptions", texts);
    let share_picture = form.read("share_picture", picture);
    let (Some(name), Some(title_pattern), Some(descriptions), Some(share_picture)) =
        (name, title_pattern, descriptions, share_picture)
    else {
        return Err(form.refuse());
    };
    Ok(WebsiteDefaults {
        name,
        title_pattern,
        descriptions,
        share_picture,
        search_engines: input.search_engines,
    })
}

/// Needs `db_to_count`, so two people who save at the same moment go one after the other.
async fn save<T>(
    db: &mut ProjectDb,
    section: Section,
    by: UserId,
    change: &Change<T>,
) -> Result<(), Error>
where
    T: Serialize + Sync,
{
    // The one who read an older value finds no row here.
    let done = if let Some(read_at) = change.changed_at {
        sqlx::query(
            "update project_settings set value = $3, changed_at = clock_timestamp(), changed_by = $4
             where project_id = $1 and section = $2 and changed_at = $5",
        )
        .bind(db.project)
        .bind(section.name())
        .bind(Json(&change.value))
        .bind(by)
        .bind(read_at)
        .execute(&mut **db)
        .await?
    } else {
        sqlx::query(
            "insert into project_settings (project_id, section, value, changed_at, changed_by)
             values ($1, $2, $3, clock_timestamp(), $4) on conflict do nothing",
        )
        .bind(db.project)
        .bind(section.name())
        .bind(Json(&change.value))
        .bind(by)
        .execute(&mut **db)
        .await?
    };
    if done.rows_affected() == 1 {
        return Ok(());
    }
    Err(Error::Conflict(
        "changed_meanwhile",
        "Someone else changed these settings while this page was open.",
    ))
}

pub async fn save_website(
    db: &mut ProjectDb,
    by: UserId,
    change: &Change<WebsiteDefaults>,
) -> Result<(), Error> {
    save(db, Section::Website, by, change).await
}

pub async fn save_content(
    db: &mut ProjectDb,
    by: UserId,
    change: &Change<ContentDefaults>,
) -> Result<(), Error> {
    save(db, Section::Content, by, change).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_pattern_names_the_title_once() {
        assert_eq!(
            title_pattern(" {title} | Example site ").as_deref(),
            Ok("{title} | Example site")
        );
        for wrong in [
            "Example site",
            "{title} {title}",
            "{title} {site}",
            "{Title}",
        ] {
            assert_eq!(title_pattern(wrong), Err("title_missing"), "{wrong}");
        }
        assert_eq!(title_pattern("  "), Err("required"));
        assert_eq!(
            title_pattern(&format!("{{title}}{}", "a".repeat(80))),
            Err("too_long")
        );
    }

    #[test]
    fn unknown_fields_are_refused_in_every_group() {
        let right = serde_json::json!({ "website": { "value": { "name": "a", "title_pattern": "{title}", "search_engines": true } } });
        assert!(serde_json::from_value::<ChangeSettings>(right.clone()).is_ok());
        for place in ["", "/website", "/website/value"] {
            let mut wrong = right.clone();
            wrong.pointer_mut(place).unwrap()["secret"] = true.into();
            assert!(
                serde_json::from_value::<ChangeSettings>(wrong).is_err(),
                "{place}"
            );
        }
        let wrong = serde_json::json!({ "content": { "value": { "needs_review": true, "x": 1 } } });
        assert!(serde_json::from_value::<ChangeSettings>(wrong).is_err());
    }
}
