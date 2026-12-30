//! How documents are stored. The value of a field stands under its slot, which never changes.
//! Everybody outside knows the field by its key, which can. This file turns one into the other,
//! and `delivery::render` does it for websites, which get only some of the fields.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::{
    dto::{ContentType, Field},
    shape::Schema,
};

/// A type of its own, so that nobody takes a slot for a key by accident.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Stored(Map<String, Value>);

impl Stored {
    pub fn write(schema: &Schema, of: &ContentType, document: &Map<String, Value>) -> Self {
        let names = Names {
            schema,
            from: |field| &field.key,
            to: |field| &field.slot,
        };
        Self(names.change(of, document))
    }

    /// With the keys that the fields have in this schema.
    pub fn read(&self, schema: &Schema, of: &ContentType) -> Map<String, Value> {
        let names = Names {
            schema,
            from: |field| &field.slot,
            to: |field| &field.key,
        };
        names.change(of, &self.0)
    }

    pub fn by_slot(&self) -> &Map<String, Value> {
        &self.0
    }

    pub fn by_slot_mut(&mut self) -> &mut Map<String, Value> {
        &mut self.0
    }
}

struct Names<'a> {
    schema: &'a Schema,
    from: fn(&Field) -> &str,
    to: fn(&Field) -> &str,
}

impl Names<'_> {
    fn change(&self, of: &ContentType, values: &Map<String, Value>) -> Map<String, Value> {
        let mut done = Map::new();
        for field in &of.fields {
            if let Some(value) = values.get((self.from)(field)) {
                done.insert((self.to)(field).to_owned(), self.inside(field, value));
            }
        }
        // What no field knows stays, but never in the place of another field.
        for (name, value) in values {
            let known = |field: &Field| (self.from)(field) == name || (self.to)(field) == name;
            if !of.fields.iter().any(known) {
                done.insert(name.clone(), value.clone());
            }
        }
        done
    }

    fn inside(&self, field: &Field, value: &Value) -> Value {
        let allowed = field.shape.components();
        match value {
            Value::Array(parts) if !allowed.is_empty() => {
                parts.iter().map(|part| self.part(&allowed, part)).collect()
            }
            part if !allowed.is_empty() => self.part(&allowed, part),
            other => other.clone(),
        }
    }

    fn part(&self, allowed: &[&str], part: &Value) -> Value {
        let of = component(allowed, part).and_then(|name| self.schema.get(name));
        match (of, part) {
            (Some(of), Value::Object(values)) => self.change(of, values).into(),
            _ => part.clone(),
        }
    }
}

/// Which component a part is. It can be missing where only one is allowed.
pub fn component<'a>(allowed: &[&'a str], part: &'a Value) -> Option<&'a str> {
    let named = part.get("_type").and_then(Value::as_str);
    named.or(allowed.first().copied())
}

/// The slot of a new field: its key, unless a field that was renamed still has that one.
pub fn free_slot(of: &ContentType, key: &str) -> String {
    let mut slot = key.to_owned();
    let mut number = 1;
    while of.fields.iter().any(|field| field.slot == slot) {
        number += 1;
        slot = format!("{key}_{number}");
    }
    slot
}

/// A type in the copy of an environment or a release. It also says where the values are, which no answer does.
#[derive(Serialize, Deserialize)]
pub struct TypeCopy {
    #[serde(flatten)]
    of: ContentType,
    /// By the ID of the field. Copies from before slots existed have none, and there the key is the slot.
    #[serde(default)]
    slots: BTreeMap<Uuid, String>,
}

impl From<&ContentType> for TypeCopy {
    fn from(of: &ContentType) -> Self {
        let slots = of.fields.iter();
        Self {
            slots: slots
                .map(|field| (field.id.0, field.slot.clone()))
                .collect(),
            of: of.clone(),
        }
    }
}

impl From<TypeCopy> for ContentType {
    fn from(mut copy: TypeCopy) -> Self {
        for field in &mut copy.of.fields {
            let slot = copy.slots.remove(&field.id.0);
            field.slot = slot.unwrap_or_else(|| field.key.clone());
        }
        copy.of
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::modules::content::{
        dto::TypeKind,
        shape::{Shape, tests::*},
    };

    fn renamed(key: &str, slot: &str, shape: Shape) -> Field {
        Field {
            slot: slot.to_owned(),
            ..field(key, shape)
        }
    }

    fn map(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn values_stay_where_they_are_when_a_field_is_renamed() {
        let blocks = Shape::Blocks {
            components: vec!["hero".to_owned()],
            fewest: None,
            most: None,
        };
        let hero = Shape::Component {
            component: "hero".to_owned(),
            many: false,
            fewest: None,
            most: None,
        };
        let schema = schema(vec![
            (
                "article",
                TypeKind::Collection,
                vec![
                    // These two swapped their keys.
                    renamed("intro", "title", text()),
                    renamed("title", "intro", text()),
                    renamed("parts", "blocks", blocks),
                    renamed("top", "top", hero),
                ],
            ),
            (
                "hero",
                TypeKind::Component,
                vec![renamed("headline", "words", text())],
            ),
        ]);
        let of = schema.get("article").unwrap();
        let document = map(json!({
            "intro": "First", "title": "Second",
            "parts": [{ "_type": "hero", "_key": "a", "headline": "In a list" }],
            "top": { "_type": "hero", "headline": "Alone" },
        }));
        let stored = Stored::write(&schema, of, &document);
        assert_eq!(
            Value::from(stored.by_slot().clone()),
            json!({
                "title": "First", "intro": "Second",
                "blocks": [{ "_type": "hero", "_key": "a", "words": "In a list" }],
                "top": { "_type": "hero", "words": "Alone" },
            })
        );
        assert_eq!(stored.read(&schema, of), document);
    }

    #[test]
    fn a_forgotten_value_never_becomes_that_of_another_field() {
        let schema = schema(vec![(
            "article",
            TypeKind::Collection,
            vec![renamed("title", "title_2", text())],
        )]);
        let of = schema.get("article").unwrap();
        let stored = Stored(map(json!({ "title": "Old", "gone": 1 })));
        assert_eq!(stored.read(&schema, of), map(json!({ "gone": 1 })));
    }

    #[test]
    fn a_new_field_gets_a_slot_of_its_own() {
        let fields = vec![
            renamed("headline", "title", text()),
            renamed("note", "title_2", text()),
        ];
        let schema = schema(vec![("article", TypeKind::Collection, fields)]);
        let of = schema.get("article").unwrap();
        assert_eq!(free_slot(of, "title"), "title_3");
        assert_eq!(free_slot(of, "headline"), "headline");
    }

    #[test]
    fn copies_remember_slots_and_answers_never_show_them() {
        let fields = vec![renamed("headline", "title", text())];
        let schema = schema(vec![("article", TypeKind::Collection, fields)]);
        let of = schema.get("article").unwrap();
        let answer = serde_json::to_value(of).unwrap();
        assert!(!answer.to_string().contains("slot"), "{answer}");
        let slot = |copy: Value| {
            let copy: TypeCopy = serde_json::from_value(copy).unwrap();
            ContentType::from(copy).fields[0].slot.clone()
        };
        assert_eq!(
            slot(serde_json::to_value(TypeCopy::from(of)).unwrap()),
            "title"
        );
        assert_eq!(slot(answer), "headline", "a copy from before");
    }
}
