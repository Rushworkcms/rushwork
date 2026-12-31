//! How documents are stored. The value of a field stands under its slot, which never changes.
//! Everybody outside knows the field by its key, which can. This file turns one into the other,
//! and `delivery::render` does it for websites, which get only some of the fields.

use std::{borrow::Cow, collections::BTreeMap};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

use super::{
    convert::{self, Earlier, Held},
    dto::{ContentType, Field, KeptValue},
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
            reading: false,
        };
        let mut stored = Self(names.change(of, document));
        after(schema, of, &mut stored.0, None);
        stored
    }

    /// Values of an earlier kind that the reader of `before` could not see are not lost by saving without them.
    pub fn keep(&mut self, schema: &Schema, of: &ContentType, before: &Self) {
        after(schema, of, &mut self.0, Some(&before.0));
    }

    /// What `read` leaves empty although a value is there.
    pub fn kept(&self, schema: &Schema, of: &ContentType) -> Vec<KeptValue> {
        let mut found = Vec::new();
        unfit(schema, of, &self.0, "", &mut found);
        found
    }

    /// With the keys that the fields have in this schema.
    pub fn read(&self, schema: &Schema, of: &ContentType) -> Map<String, Value> {
        let names = Names {
            schema,
            reading: true,
        };
        names.change(of, &self.0)
    }

    /// Takes out what websites may not see. Returns whether there was anything.
    pub fn take_private(&mut self, schema: &Schema, of: &ContentType) -> bool {
        take_private(schema, of, &mut self.0)
    }

    /// The document that an app sent, with the private values that it could not see and therefore left out.
    pub fn with_private(
        &self,
        schema: &Schema,
        of: &ContentType,
        given: &Map<String, Value>,
    ) -> Map<String, Value> {
        let mut given = given.clone();
        give_private(schema, of, &mut given, &self.read(schema, of));
        given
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
    /// From slots to keys. Otherwise the other way round.
    reading: bool,
}

impl Names<'_> {
    fn change(&self, of: &ContentType, values: &Map<String, Value>) -> Map<String, Value> {
        let values = if self.reading {
            convert::present(of, values)
        } else {
            Cow::Borrowed(values)
        };
        let names = |field: &'_ Field| -> (String, String) {
            let (slot, key) = (field.slot.clone(), field.key.clone());
            if self.reading {
                (slot, key)
            } else {
                (key, slot)
            }
        };
        let names: Vec<_> = of.fields.iter().map(names).collect();
        let mut done = Map::new();
        for (field, (from, to)) in of.fields.iter().zip(&names) {
            if let Some(value) = values.get(from).filter(|value| !value.is_null()) {
                done.insert(to.clone(), self.inside(field, value));
            }
        }
        // What no field knows stays, but never in the place of another field.
        for (name, value) in values.iter() {
            if !names.iter().any(|(from, to)| from == name || to == name) {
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

/// Marks fields as empty that had another kind `before`, or an earlier value would come back.
/// A value from then that is still the same stays where it was, so an environment with the earlier kind can take it.
fn after(
    schema: &Schema,
    of: &ContentType,
    values: &mut Map<String, Value>,
    before: Option<&Map<String, Value>>,
) {
    for field in &of.fields {
        if !field.earlier.is_empty() {
            let own = values.get(&field.slot).filter(|value| !value.is_null());
            let old = before.map(|before| convert::before_change(field, before));
            match (own, old.flatten()) {
                // Nobody changed it, or nobody could see it.
                (Some(own), Some((slot, value, Ok(read)))) if *own == read => {
                    values.remove(&field.slot);
                    values.insert(slot.to_owned(), value.clone());
                    continue;
                }
                (None, Some((slot, value, Err(_)))) => {
                    values.remove(&field.slot);
                    values.insert(slot.to_owned(), value.clone());
                    continue;
                }
                (None, _) => {
                    values.insert(field.slot.clone(), Value::Null);
                    continue;
                }
                _ => {}
            }
        }
        let allowed = field.shape.components();
        let Some(value) = values.get_mut(&field.slot).filter(|_| !allowed.is_empty()) else {
            continue;
        };
        let old = before.map(|before| convert::held(field, before));
        let old = match &old {
            Some(Held::Value(old)) => Some(old.as_ref()),
            _ => None,
        };
        let parts = match value {
            Value::Array(parts) => parts.iter_mut().collect(),
            part => vec![part],
        };
        for part in parts {
            let old = old.and_then(|old| same_part(old, part));
            let of = component(&allowed, part).and_then(|name| schema.get(name));
            if let (Some(of), Some(values)) = (of, part.as_object_mut()) {
                after(schema, of, values, old);
            }
        }
    }
}

/// The part that stood in the same place, by its `_key`, if it is of the same component.
fn same_part<'a>(old: &'a Value, part: &Value) -> Option<&'a Map<String, Value>> {
    let found = match old {
        Value::Array(parts) => parts.iter().find(|old| old.get("_key") == part.get("_key")),
        one => Some(one),
    };
    let found = found.filter(|old| old.get("_type") == part.get("_type"));
    found.and_then(Value::as_object)
}

fn take_private(schema: &Schema, of: &ContentType, values: &mut Map<String, Value>) -> bool {
    let mut found = false;
    for field in &of.fields {
        let allowed = field.shape.components();
        for slot in field.slots() {
            if field.settings.private {
                found |= values.remove(slot).is_some();
                continue;
            }
            let Some(value) = values.get_mut(slot).filter(|_| !allowed.is_empty()) else {
                continue;
            };
            let parts = match value {
                Value::Array(parts) => parts.iter_mut().collect(),
                part => vec![part],
            };
            for part in parts {
                let of = component(&allowed, part).and_then(|name| schema.get(name));
                if let (Some(of), Some(values)) = (of, part.as_object_mut()) {
                    found |= take_private(schema, of, values);
                }
            }
        }
    }
    found
}

/// Both documents are by key here. A `null` that was sent empties the field.
fn give_private(
    schema: &Schema,
    of: &ContentType,
    given: &mut Map<String, Value>,
    before: &Map<String, Value>,
) {
    for field in &of.fields {
        let Some(old) = before.get(&field.key) else {
            continue;
        };
        if field.settings.private {
            given
                .entry(field.key.clone())
                .or_insert_with(|| old.clone());
            continue;
        }
        let allowed = field.shape.components();
        let Some(value) = given.get_mut(&field.key).filter(|_| !allowed.is_empty()) else {
            continue;
        };
        let parts = match value {
            Value::Array(parts) => parts.iter_mut().collect(),
            part => vec![part],
        };
        for part in parts {
            let old = same_part(old, part);
            let of = component(&allowed, part).and_then(|name| schema.get(name));
            if let (Some(of), Some(values), Some(old)) = (of, part.as_object_mut(), old) {
                give_private(schema, of, values, old);
            }
        }
    }
}

/// How much of a kept value is shown.
const SHOWN: usize = 200;

fn unfit(
    schema: &Schema,
    of: &ContentType,
    values: &Map<String, Value>,
    path: &str,
    found: &mut Vec<KeptValue>,
) {
    for field in of.fields.iter().filter(|field| field.active()) {
        let here = format!("{path}{}", field.key);
        let value = match convert::held(field, values) {
            Held::Nothing => continue,
            Held::Value(value) => value,
            Held::Unfit(value, fault) => {
                found.push(KeptValue {
                    path: here,
                    value: match value {
                        Value::String(text) => Some(text.chars().take(SHOWN).collect()),
                        Value::Number(_) | Value::Bool(_) => Some(value.to_string()),
                        _ => None,
                    },
                    problem: fault.problem,
                    expected: fault.expected,
                });
                continue;
            }
        };
        let allowed = field.shape.components();
        if allowed.is_empty() {
            continue;
        }
        let listed = value.is_array();
        let parts = value
            .as_array()
            .map_or(std::slice::from_ref(value.as_ref()), |all| all);
        for part in parts {
            let of = component(&allowed, part).and_then(|name| schema.get(name));
            let place = part.get("_key").and_then(Value::as_str).filter(|_| listed);
            let below =
                place.map_or_else(|| format!("{here}/"), |place| format!("{here}/{place}/"));
            if let (Some(of), Some(values)) = (of, part.as_object()) {
                unfit(schema, of, values, &below, found);
            }
        }
    }
}

/// Which component a part is. It can be missing where only one is allowed.
pub fn component<'a>(allowed: &[&'a str], part: &'a Value) -> Option<&'a str> {
    let named = part.get("_type").and_then(Value::as_str);
    named.or(allowed.first().copied())
}

/// A slot for new values: the key, unless some field has or had that one.
pub fn free_slot(of: &ContentType, key: &str) -> String {
    let mut slot = key.to_owned();
    let mut number = 1;
    while of
        .fields
        .iter()
        .any(|field| field.slots().any(|taken| taken == slot))
    {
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
    /// Only of fields that had another kind before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    earlier: BTreeMap<Uuid, Vec<Earlier>>,
}

impl From<&ContentType> for TypeCopy {
    fn from(of: &ContentType) -> Self {
        let slots = of.fields.iter();
        Self {
            slots: slots
                .map(|field| (field.id.0, field.slot.clone()))
                .collect(),
            earlier: (of.fields.iter())
                .filter(|field| !field.earlier.is_empty())
                .map(|field| (field.id.0, field.earlier.clone()))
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
            field.earlier = copy.earlier.remove(&field.id.0).unwrap_or_default();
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
