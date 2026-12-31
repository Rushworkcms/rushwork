use std::fmt::Write;

use axum::{
    Json,
    extract::{Path, RawQuery, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    access::KeyAccess,
    dto::{
        DeliveredEntries, DeliveredEntry, DeliveredFile, DeliveredLanguages, DeliveredSite,
        InLanguage, KeyCheck, Listing, Reading, SharePicture,
    },
    query,
    render::{self, Reader},
    store::{self, Place, Row, Scope},
};
use crate::{
    App,
    error::{Error, ErrorBody},
    modules::{
        content::{
            dto::{ContentType, TypeKind},
            shape::Schema,
            types,
        },
        media as files,
        projects::{access::ProjectDb, ids::MediaId, settings},
        websites::dto::EnvironmentKind,
    },
};

/// Test a key.
#[utoipa::path(get, path = "/delivery/v1/key", tag = "Delivery", security(("key" = [])), responses(
    (status = 200, body = KeyCheck, description = "The project and the environment of the key"),
    (status = 401, body = ErrorBody, description = "`key_invalid`: wrong, ended, revoked or unknown"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`: a public key on a website that is not verified. `browser_refused`: a secret key in a browser. `address_not_allowed`: a secret key outside its networks."),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn key(access: KeyAccess) -> Result<Json<KeyCheck>, Error> {
    Ok(Json(KeyCheck {
        project: access.project_name,
        environment: access.environment_kind,
        kind: access.kind,
        drafts: access.drafts,
    }))
}

/// Browsers may keep an answer, and ask each time whether it is still right.
/// Nobody between them and this server may, because the key decides what an answer holds.
fn answer(headers: &HeaderMap, body: &impl Serialize) -> Result<Response, Error> {
    let body = serde_json::to_vec(body).map_err(|_| Error::Internal)?;
    let mut tag = String::from("\"");
    for byte in Sha256::digest(&body).iter().take(16) {
        write!(tag, "{byte:02x}").map_err(|_| Error::Internal)?;
    }
    tag.push('"');
    let asked = headers.get(header::IF_NONE_MATCH);
    let same = asked
        .and_then(|asked| asked.to_str().ok())
        .is_some_and(|asked| {
            asked
                .split(',')
                .any(|asked| asked.trim().trim_start_matches("W/") == tag)
        });
    let mut response = if same {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let json = HeaderValue::from_static("application/json");
        ([(header::CONTENT_TYPE, json)], body).into_response()
    };
    let headers = response.headers_mut();
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, no-cache"),
    );
    headers.insert(header::VARY, HeaderValue::from_static("Authorization"));
    let tag = HeaderValue::from_str(&tag).map_err(|_| Error::Internal)?;
    headers.insert(header::ETAG, tag);
    Ok(response)
}

/// What every question about content starts with.
struct Asked {
    app: App,
    db: ProjectDb,
    schema: Schema,
    scope: Scope,
    main: String,
    languages: Vec<String>,
}

impl Asked {
    async fn new(app: App, access: &KeyAccess) -> Result<Self, Error> {
        let mut db = access.db().await?;
        let schema =
            types::delivered_schema(&mut db, access.environment, access.environment_kind).await?;
        let scope = Scope::new(&mut db, access, &schema).await?;
        let languages = store::languages(&mut db).await?;
        let main = languages.iter().find(|language| language.main);
        Ok(Self {
            app,
            scope,
            schema,
            main: main.ok_or(Error::Internal)?.code.clone(),
            languages: languages
                .into_iter()
                .map(|language| language.code)
                .collect(),
            db,
        })
    }

    /// Components have no entries of their own.
    fn of(&self, key: &str) -> Result<&ContentType, Error> {
        let of = self.schema.get(key);
        of.filter(|of| of.kind != TypeKind::Component)
            .ok_or(Error::NotFound)
    }

    fn language(&self, asked: Option<&str>) -> Result<String, Error> {
        let language = asked.unwrap_or(&self.main);
        if self.languages.iter().any(|known| known == language) {
            return Ok(language.to_owned());
        }
        Err(Error::InvalidFields(vec![("language", "unknown")]))
    }

    async fn render(
        &mut self,
        reading: &Reading,
        language: &str,
        rows: Vec<Row>,
    ) -> Result<Vec<DeliveredEntry>, Error> {
        let place = Place {
            scope: &self.scope,
            main: &self.main,
            language,
        };
        let reader = Reader {
            schema: &self.schema,
            place: &place,
            storage: self.app.storage.as_deref(),
            include: reading.include,
            only: reading.fields.as_ref(),
        };
        reader.render(&mut self.db, rows).await
    }

    async fn one(
        mut self,
        headers: &HeaderMap,
        query: Option<&str>,
        of: &str,
        name: Option<&str>,
    ) -> Result<Response, Error> {
        let of = self.of(of)?;
        let reading = query::one(query, of)?;
        let (of, language) = (of.id, self.language(reading.language.as_deref())?);
        let id = name.and_then(|name| name.parse::<Uuid>().ok());
        let slug = name.filter(|_| id.is_none());
        let place = Place {
            scope: &self.scope,
            main: &self.main,
            language: &language,
        };
        let row = store::one(&mut self.db, &place, of, id, slug).await?;
        let row = row.ok_or(Error::NotFound)?;
        let entries = self.render(&reading, &language, vec![row]).await?;
        answer(headers, &entries.first().ok_or(Error::Internal)?)
    }
}

/// The languages of the project, the main one first.
#[utoipa::path(get, path = "/delivery/v1/languages", tag = "Delivery", security(("key" = [])), responses(
    (status = 200, body = DeliveredLanguages, description = "The languages, the main one first"),
    (status = 304, description = "The same as the answer with the tag in `if-none-match`"),
    (status = 401, body = ErrorBody, description = "`key_invalid`"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`, `browser_refused` or `address_not_allowed`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn languages(access: KeyAccess, headers: HeaderMap) -> Result<Response, Error> {
    let mut db = access.db().await?;
    let languages = store::languages(&mut db).await?;
    answer(&headers, &DeliveredLanguages { languages })
}

/// The website defaults of the project: texts for pages that have none of their own.
#[utoipa::path(get, path = "/delivery/v1/site", tag = "Delivery", security(("key" = [])), responses(
    (status = 200, body = DeliveredSite, description = "The texts, the share picture, and whether search engines may list the website"),
    (status = 304, description = "The same as the answer with the tag in `if-none-match`"),
    (status = 401, body = ErrorBody, description = "`key_invalid`"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`, `browser_refused` or `address_not_allowed`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn site(
    State(app): State<App>,
    access: KeyAccess,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let mut db = access.db().await?;
    let defaults = settings::website(&mut db).await?;
    let languages = store::languages(&mut db).await?;
    let mut descriptions = defaults.descriptions;
    descriptions.retain(|code, _| languages.iter().any(|language| language.code == *code));
    let picture = match defaults.share_picture {
        Some(id) => files::store::delivered(&mut db, &[id.0], false)
            .await?
            .pop(),
        None => None,
    };
    let picture = picture.map(|row| row.shown(app.storage.as_deref()));
    answer(
        &headers,
        &DeliveredSite {
            name: Some(defaults.name).filter(|name| !name.is_empty()),
            title_pattern: defaults.title_pattern,
            descriptions,
            share_picture: picture.map(|picture| SharePicture {
                url: picture.url,
                width: picture.width,
                height: picture.height,
                sizes: picture.sizes,
                descriptions: picture.descriptions,
            }),
            search_engines: defaults.search_engines
                && access.environment_kind == EnvironmentKind::Production,
        },
    )
}

/// Read the entries of a content type.
#[utoipa::path(get, path = "/delivery/v1/content/{type}", tag = "Delivery", security(("key" = [])), params(("type" = String, Path, example = "article"), Reading, Listing), responses(
    (status = 200, body = DeliveredEntries, description = "The entries, with the number of all of them"),
    (status = 304, description = "The same as the answer with the tag in `if-none-match`"),
    (status = 401, body = ErrorBody, description = "`key_invalid`"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`, `browser_refused` or `address_not_allowed`"),
    (status = 404, body = ErrorBody, description = "There is no such content type"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `language`, `fields`, `sort`, `where`, `page`, `per_page`, `include` or `query`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn list(
    State(app): State<App>,
    access: KeyAccess,
    Path(of): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let mut asked = Asked::new(app, &access).await?;
    let indexed = asked.of(&of)?.fields.iter().any(|one| one.settings.filter);
    let ready = asked.scope.ready(&mut asked.db, indexed).await?;
    let of = asked.of(&of)?;
    let (reading, listing, filters) = query::many(query.as_deref(), of, &ready)?;
    let (of, language) = (of.id, asked.language(reading.language.as_deref())?);
    let place = Place {
        scope: &asked.scope,
        main: &asked.main,
        language: &language,
    };
    let (rows, total) = store::list(&mut asked.db, &place, of, &listing, &filters).await?;
    let entries = asked.render(&reading, &language, rows).await?;
    let Listing { page, per_page, .. } = listing;
    answer(
        &headers,
        &DeliveredEntries {
            entries,
            page,
            per_page,
            total,
        },
    )
}

/// Read one entry by its address or its ID.
#[utoipa::path(get, path = "/delivery/v1/content/{type}/{entry}", tag = "Delivery", security(("key" = [])), params(("type" = String, Path, example = "article"), ("entry" = String, Path, example = "opening-hours"), Reading), responses(
    (status = 200, body = DeliveredEntry, description = "The entry, with its content"),
    (status = 304, description = "The same as the answer with the tag in `if-none-match`"),
    (status = 401, body = ErrorBody, description = "`key_invalid`"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`, `browser_refused` or `address_not_allowed`"),
    (status = 404, body = ErrorBody, description = "It does not exist, or it is not published in this language"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `language`, `fields`, `include` or `query`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn read(
    State(app): State<App>,
    access: KeyAccess,
    Path((of, entry)): Path<(String, String)>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let asked = Asked::new(app, &access).await?;
    asked
        .one(&headers, query.as_deref(), &of, Some(&entry))
        .await
}

/// Read the only entry of a type of the kind "single".
#[utoipa::path(get, path = "/delivery/v1/single/{type}", tag = "Delivery", security(("key" = [])), params(("type" = String, Path, example = "settings"), Reading), responses(
    (status = 200, body = DeliveredEntry, description = "The entry, with its content"),
    (status = 304, description = "The same as the answer with the tag in `if-none-match`"),
    (status = 401, body = ErrorBody, description = "`key_invalid`"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`, `browser_refused` or `address_not_allowed`"),
    (status = 404, body = ErrorBody, description = "There is no such content type, or its entry is not published in this language"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `language`, `fields`, `include` or `query`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn single(
    State(app): State<App>,
    access: KeyAccess,
    Path(of): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let asked = Asked::new(app, &access).await?;
    if asked.of(&of)?.kind != TypeKind::Single {
        return Err(Error::NotFound);
    }
    asked.one(&headers, query.as_deref(), &of, None).await
}

/// Read one file by its ID, if something you may read shows it.
#[utoipa::path(get, path = "/delivery/v1/media/{id}", tag = "Delivery", security(("key" = [])), params(("id" = MediaId, Path), InLanguage), responses(
    (status = 200, body = DeliveredFile, description = "The file, with its address and its sizes"),
    (status = 304, description = "The same as the answer with the tag in `if-none-match`"),
    (status = 401, body = ErrorBody, description = "`key_invalid`"),
    (status = 403, body = ErrorBody, description = "`origin_not_allowed`, `browser_refused` or `address_not_allowed`"),
    (status = 404, body = ErrorBody, description = "It does not exist, or nothing published shows it"),
    (status = 422, body = ErrorBody, description = "`invalid_fields`: `language` or `query`"),
    (status = 429, body = ErrorBody, description = "`too_many`")
))]
pub async fn media(
    State(app): State<App>,
    access: KeyAccess,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
    headers: HeaderMap,
) -> Result<Response, Error> {
    let mut asked = Asked::new(app, &access).await?;
    let language = query::in_language(query.as_deref())?.language;
    let language = asked.language(language.as_deref())?;
    let id: Uuid = id.parse().map_err(|_| Error::NotFound)?;
    let mut shown = false;
    for page in 0..store::MOST_NAMING_PAGES {
        let naming = store::naming(&mut asked.db, &asked.scope, &asked.main, id, page).await?;
        shown = naming.iter().any(|(of, document)| {
            let of = asked.schema.get(of);
            of.is_some_and(|of| render::shows(&asked.schema, of, document.by_slot(), id))
        });
        if shown || naming.is_empty() {
            break;
        }
    }
    if !shown {
        return Err(Error::NotFound);
    }
    let row = files::store::delivered(&mut asked.db, &[id], asked.scope.drafts)
        .await?
        .pop();
    let storage = asked.app.storage.as_deref();
    let file = render::file(row.ok_or(Error::NotFound)?, storage, &language, &asked.main);
    answer(&headers, &file)
}
