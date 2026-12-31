//! Turns stored documents into what websites get: IDs of entries and files become the things themselves.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde_json::{Map, Value};
use uuid::Uuid;

use super::{
    dto::{DeliveredEntry, DeliveredFile},
    store::{self, Place, Row},
};
use crate::{
    error::Error,
    modules::{
        content::{
            convert::present,
            dto::{ContentType, Field},
            rich_text::{Text, TextForm},
            shape::{Schema, Shape},
        },
        media,
        projects::access::ProjectDb,
    },
    storage::Storage,
};

/// Others that one answer can point to, and how often one can stand in it.
const MOST_FOUND: usize = 1000;
const MOST_SHOWN: usize = 5000;

fn too_much() -> Error {
    Error::InvalidFields(vec![("include", "too_much")])
}

/// Everything that one answer needs, read before it is put together.
pub struct Reader<'a> {
    pub schema: &'a Schema,
    pub place: &'a Place<'a>,
    pub storage: Option<&'a Storage>,
    pub include: u8,
    /// Only for the entries that were asked for. Those they point to come whole.
    pub only: Option<&'a BTreeSet<String>>,
}

pub fn file(
    row: media::store::Row,
    storage: Option<&Storage>,
    language: &str,
    main: &str,
) -> DeliveredFile {
    let mut file = row.shown(storage);
    let description = file.descriptions.remove(language);
    let caption = file.captions.remove(language);
    DeliveredFile {
        description: description.or_else(|| file.descriptions.remove(main)),
        caption: caption.or_else(|| file.captions.remove(main)),
        id: file.id,
        kind: file.kind,
        name: file.name,
        content_type: file.content_type,
        bytes: file.bytes,
        url: file.url,
        width: file.width,
        height: file.height,
        sizes: file.sizes,
        poster: file.poster,
        seconds: file.seconds,
    }
}

struct Known {
    entries: BTreeMap<Uuid, Row>,
    media: BTreeMap<Uuid, DeliveredFile>,
    shown: usize,
}

impl Reader<'_> {
    pub async fn render(
        &self,
        db: &mut ProjectDb,
        rows: Vec<Row>,
    ) -> Result<Vec<DeliveredEntry>, Error> {
        let top: Vec<Uuid> = rows.iter().map(|row| row.id.0).collect();
        let mut files = BTreeSet::new();
        let mut entries = BTreeMap::new();
        let mut level = rows;
        // With more levels, one of them can come up again below another, and then it comes whole.
        let only = self.only.filter(|_| self.include == 0);
        for _ in 0..=self.include {
            let mut wanted = BTreeSet::new();
            for row in &level {
                if let Some(of) = self.schema.get(&row.r#type) {
                    let document = row.document.by_slot();
                    collect(self.schema, of, only, document, &mut wanted, &mut files);
                }
            }
            entries.extend(level.into_iter().map(|row| (row.id.0, row)));
            wanted.retain(|id| !entries.contains_key(id));
            if entries.len() + wanted.len() > MOST_FOUND {
                return Err(too_much());
            }
            let wanted: Vec<Uuid> = wanted.into_iter().collect();
            level = store::of_ids(db, self.place, &wanted).await?;
        }
        entries.extend(level.into_iter().map(|row| (row.id.0, row)));

        let files: Vec<Uuid> = files.into_iter().collect();
        let files = media::store::delivered(db, &files, self.place.scope.drafts).await?;
        let files = files.into_iter().map(|row| {
            let (language, main) = (self.place.language, self.place.main);
            (row.id.0, file(row, self.storage, language, main))
        });
        let mut known = Known {
            entries,
            media: files.collect(),
            shown: 0,
        };
        let mut done = Vec::with_capacity(top.len());
        for id in top {
            let levels = usize::from(self.include) + 1;
            done.extend(self.entry(&mut known, id, levels, self.only)?);
        }
        Ok(done)
    }

    /// `None` when websites do not get it. `levels` counts how many more may carry their content.
    fn entry(
        &self,
        known: &mut Known,
        id: Uuid,
        levels: usize,
        only: Option<&BTreeSet<String>>,
    ) -> Result<Option<DeliveredEntry>, Error> {
        known.shown += 1;
        if known.shown > MOST_SHOWN {
            return Err(too_much());
        }
        let Some(row) = known.entries.get(&id) else {
            return Ok(None);
        };
        // Without its type there is nothing to say how it looks, so websites do not hear of it.
        let Some(of) = self.schema.get(&row.r#type) else {
            return Ok(None);
        };
        let mut entry = DeliveredEntry {
            id: row.id,
            r#type: row.r#type.clone(),
            slug: row.slug.clone(),
            language: row.language.clone(),
            languages: row.languages.clone(),
            first_published_at: row.first_published_at,
            published_at: row.published_at,
            content: None,
        };
        if levels > 0 {
            let document = row.document.by_slot().clone();
            entry.content = Some(self.fields(known, of, only, &document, levels - 1)?);
        }
        Ok(Some(entry))
    }

    /// Only fields that the type has in this environment.
    fn fields(
        &self,
        known: &mut Known,
        of: &ContentType,
        only: Option<&BTreeSet<String>>,
        document: &Map<String, Value>,
        levels: usize,
    ) -> Result<Map<String, Value>, Error> {
        let document = &*present(of, document);
        let mut done = Map::new();
        for field in chosen(of, only, document) {
            let Some(value) = document.get(&field.slot) else {
                continue;
            };
            let value = match &field.shape {
                Shape::Reference { .. }
                | Shape::Media { .. }
                | Shape::Component { .. }
                | Shape::Blocks { .. } => self.parts(known, &field.shape, value, levels)?,
                Shape::RichText(rules) => {
                    let file = |id| serde_json::to_value(known.media.get(&id)?).ok();
                    Some(Text::read(value).deliver(value, rules.form(), file))
                }
                _ => Some(value.clone()),
            };
            if let Some(value) = value {
                done.insert(field.key.clone(), value);
            }
        }
        Ok(done)
    }

    fn parts(
        &self,
        known: &mut Known,
        shape: &Shape,
        value: &Value,
        levels: usize,
    ) -> Result<Option<Value>, Error> {
        let mut done = Vec::new();
        for value in each(value) {
            done.extend(self.part(known, shape, value, levels)?);
        }
        Ok(if value.is_array() {
            Some(done.into())
        } else {
            done.pop()
        })
    }

    fn part(
        &self,
        known: &mut Known,
        shape: &Shape,
        value: &Value,
        levels: usize,
    ) -> Result<Option<Value>, Error> {
        let id = || value.as_str()?.parse::<Uuid>().ok();
        match shape {
            Shape::Reference { .. } => {
                let Some(id) = id() else { return Ok(None) };
                value_of(self.entry(known, id, levels, None)?)
            }
            Shape::Media { .. } => value_of(id().and_then(|id| known.media.get(&id))),
            _ => {
                let Some(part) = value.as_object() else {
                    return Ok(None);
                };
                let Some(of) = component(self.schema, part) else {
                    return Ok(None);
                };
                let mut done = self.fields(known, of, None, part, levels)?;
                for name in ["_type", "_key"] {
                    if let Some(value) = part.get(name) {
                        done.insert(name.to_owned(), value.clone());
                    }
                }
                Ok(Some(done.into()))
            }
        }
    }
}

/// The IDs in a document, as deep as its components go.
fn collect(
    schema: &Schema,
    of: &ContentType,
    only: Option<&BTreeSet<String>>,
    document: &Map<String, Value>,
    entries: &mut BTreeSet<Uuid>,
    files: &mut BTreeSet<Uuid>,
) {
    let document = &*present(of, document);
    for field in chosen(of, only, document) {
        let Some(value) = document.get(&field.slot) else {
            continue;
        };
        let ids = each(value).filter_map(|value| value.as_str()?.parse::<Uuid>().ok());
        match &field.shape {
            Shape::Reference { .. } => entries.extend(ids),
            Shape::Media { .. } => files.extend(ids),
            Shape::RichText(rules) if rules.form() != TextForm::Earlier => {
                files.extend(Text::read(value).pictures().map(|(_, file)| file));
            }
            Shape::Component { .. } | Shape::Blocks { .. } => {
                for part in each(value).filter_map(Value::as_object) {
                    if let Some(of) = component(schema, part) {
                        collect(schema, of, None, part, entries, files);
                    }
                }
            }
            _ => {}
        }
    }
}

fn component<'a>(schema: &'a Schema, part: &Map<String, Value>) -> Option<&'a ContentType> {
    schema.get(part.get("_type")?.as_str()?)
}

fn value_of(thing: Option<impl Serialize>) -> Result<Option<Value>, Error> {
    let value = thing.map(serde_json::to_value).transpose();
    value.map_err(|_| Error::Internal)
}

/// The fields that websites get of this document, or those of them that were asked for.
/// Private ones never pass, whatever a copy still holds (ASVS 8.2.3).
fn chosen<'a>(
    of: &'a ContentType,
    only: Option<&BTreeSet<String>>,
    document: &Map<String, Value>,
) -> impl Iterator<Item = &'a Field> {
    of.fields.iter().filter(move |field| {
        field.is_public()
            && only.is_none_or(|only| only.contains(&field.key))
            && field.is_shown(of, document, |field| &field.slot)
    })
}

/// Whether websites see this file in this document.
pub fn shows(schema: &Schema, of: &ContentType, document: &Map<String, Value>, file: Uuid) -> bool {
    let (mut entries, mut files) = (BTreeSet::new(), BTreeSet::new());
    collect(schema, of, None, document, &mut entries, &mut files);
    files.contains(&file)
}

/// The values of a list, or the one value itself.
fn each(value: &Value) -> impl Iterator<Item = &Value> {
    match value {
        Value::Array(values) => values.iter(),
        other => std::slice::from_ref(other).iter(),
    }
}
