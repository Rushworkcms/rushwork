//! Turns stored documents into what websites get: IDs of entries and files become the things themselves.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    dto::DeliveredEntry,
    store::{self, Place, Row},
};
use crate::{
    error::Error,
    modules::{
        content::{
            dto::ContentType,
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
}

struct Known {
    entries: BTreeMap<Uuid, Row>,
    media: BTreeMap<Uuid, Value>,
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
        for _ in 0..=self.include {
            let mut wanted = BTreeSet::new();
            for row in &level {
                if let Some(of) = self.schema.get(&row.r#type) {
                    self.collect(of, &row.document, &mut wanted, &mut files);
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
        let files = media::store::delivered(db, &files).await?;
        let files = files.into_iter().map(|row| (row.id.0, self.file(row)));
        let mut known = Known {
            entries,
            media: files.collect(),
            shown: 0,
        };
        let mut done = Vec::with_capacity(top.len());
        for id in top {
            done.extend(self.entry(&mut known, id, usize::from(self.include) + 1)?);
        }
        Ok(done)
    }

    fn file(&self, row: media::store::Row) -> Value {
        let file = row.shown(self.storage);
        let words = &file.descriptions;
        let description = words
            .get(self.place.language)
            .or_else(|| words.get(self.place.main));
        json!({
            "id": file.id, "kind": file.kind, "name": file.name, "content_type": file.content_type, "bytes": file.bytes,
            "url": file.url, "width": file.width, "height": file.height, "sizes": file.sizes, "description": description,
        })
    }

    /// The IDs in a document, as deep as its components go.
    fn collect(
        &self,
        of: &ContentType,
        document: &Map<String, Value>,
        entries: &mut BTreeSet<Uuid>,
        files: &mut BTreeSet<Uuid>,
    ) {
        for field in of.fields.iter().filter(|field| field.active()) {
            let Some(value) = document.get(&field.key) else {
                continue;
            };
            let ids = each(value).filter_map(|value| value.as_str()?.parse::<Uuid>().ok());
            match &field.shape {
                Shape::Reference { .. } => entries.extend(ids),
                Shape::Media { .. } => files.extend(ids),
                Shape::Component { .. } | Shape::Blocks { .. } => {
                    for part in each(value).filter_map(Value::as_object) {
                        if let Some(of) = self.component(part) {
                            self.collect(of, part, entries, files);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn component(&self, part: &Map<String, Value>) -> Option<&ContentType> {
        self.schema.get(part.get("_type")?.as_str()?)
    }

    /// `None` when websites do not get it. `levels` counts how many more may carry their content.
    fn entry(
        &self,
        known: &mut Known,
        id: Uuid,
        levels: usize,
    ) -> Result<Option<DeliveredEntry>, Error> {
        known.shown += 1;
        if known.shown > MOST_SHOWN {
            return Err(too_much());
        }
        let Some(row) = known.entries.get(&id) else {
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
            let of = self.schema.get(&entry.r#type).ok_or(Error::Internal)?;
            let document = row.document.0.clone();
            entry.content = Some(self.fields(known, of, &document, levels - 1)?);
        }
        Ok(Some(entry))
    }

    /// Only fields that the type still has. A retired one is gone from websites at once.
    fn fields(
        &self,
        known: &mut Known,
        of: &ContentType,
        document: &Map<String, Value>,
        levels: usize,
    ) -> Result<Map<String, Value>, Error> {
        let mut done = Map::new();
        for field in of.fields.iter().filter(|field| field.active()) {
            let Some(value) = document.get(&field.key) else {
                continue;
            };
            let value = match &field.shape {
                Shape::Reference { .. }
                | Shape::Media { .. }
                | Shape::Component { .. }
                | Shape::Blocks { .. } => self.parts(known, &field.shape, value, levels)?,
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
                let entry = self.entry(known, id, levels)?;
                let entry = entry.map(serde_json::to_value).transpose();
                entry.map_err(|_| Error::Internal)
            }
            Shape::Media { .. } => Ok(id().and_then(|id| known.media.get(&id).cloned())),
            _ => {
                let Some(part) = value.as_object() else {
                    return Ok(None);
                };
                let Some(of) = self.component(part) else {
                    return Ok(None);
                };
                let mut done = self.fields(known, of, part, levels)?;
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

/// The values of a list, or the one value itself.
fn each(value: &Value) -> impl Iterator<Item = &Value> {
    match value {
        Value::Array(values) => values.iter(),
        other => std::slice::from_ref(other).iter(),
    }
}
