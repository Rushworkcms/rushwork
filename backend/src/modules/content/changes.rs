//! What a draft would make of a type. Nothing here asks the database.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use time::OffsetDateTime;
use utoipa::ToSchema;

use super::{
    convert,
    dto::{ContentType, Field, TypeKind},
    handlers::sentence,
    releases::compare::with_components,
    settings::{self, Settings},
    shape::{self, Schema, Shape},
    stored,
};
use crate::modules::{auth::domain::fields, projects::ids::FieldId};

/// A field of a draft or of an earlier version. Where its values are stored is not in here, and nobody can say it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct DraftField {
    pub id: FieldId,
    #[schema(example = "headline")]
    pub key: String,
    #[schema(example = "Headline")]
    pub name: String,
    pub help: String,
    pub shape: Shape,
    pub required: bool,
    pub localized: bool,
    #[serde(default)]
    pub settings: Settings,
    /// Hidden from editors and websites. Its values are kept.
    #[serde(default)]
    pub retired: bool,
}

impl From<&Field> for DraftField {
    fn from(field: &Field) -> Self {
        Self {
            id: field.id,
            key: field.key.clone(),
            name: field.name.clone(),
            help: field.help.clone(),
            shape: field.shape.clone(),
            required: field.required,
            localized: field.localized,
            settings: field.settings.clone(),
            retired: !field.active(),
        }
    }
}

pub fn fields_of(of: &ContentType) -> Vec<DraftField> {
    of.fields.iter().map(DraftField::from).collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Change {
    New,
    /// It has another name in the API.
    Renamed,
    KindChanged,
    /// Its name, its help, a rule or a setting.
    Changed,
    Retired,
    Restored,
}

#[derive(Debug, PartialEq, Serialize, ToSchema)]
pub struct FieldNote {
    pub id: FieldId,
    pub key: String,
    pub name: String,
    pub changes: Vec<Change>,
    /// Only when it was renamed.
    pub old_key: Option<String>,
    /// What is different, such as `required`, `longest` or `private`. Never the values.
    #[schema(example = json!(["required"]))]
    pub settings: Vec<String>,
}

/// The names of everything that differs between two forms of a field.
fn differing(new: &DraftField, old: &DraftField) -> Vec<String> {
    fn parts(value: &impl Serialize) -> Map<String, Value> {
        match serde_json::to_value(value) {
            Ok(Value::Object(parts)) => parts,
            _ => Map::new(),
        }
    }
    let mut found: Vec<String> = [
        ("name", new.name != old.name),
        ("help", new.help != old.help),
        ("required", new.required != old.required),
        ("localized", new.localized != old.localized),
    ]
    .into_iter()
    .filter(|(_, differs)| *differs)
    .map(|(name, _)| name.to_owned())
    .collect();
    for (new, old) in [
        (parts(&new.shape), parts(&old.shape)),
        (parts(&new.settings), parts(&old.settings)),
    ] {
        let names: BTreeSet<&String> = new.keys().chain(old.keys()).collect();
        let differs = |name: &&String| {
            let one =
                |parts: &Map<String, Value>| parts.get(*name).filter(|it| !it.is_null()).cloned();
            one(&new) != one(&old)
        };
        found.extend(names.into_iter().filter(differs).cloned());
    }
    found
}

/// The fields that differ, in the order of the new ones, and whether the others stand in another order.
pub fn between(new: &[DraftField], old: &[DraftField]) -> (Vec<FieldNote>, bool) {
    let notes = new.iter().filter_map(|field| {
        let note = |changes, old_key, settings| FieldNote {
            id: field.id,
            key: field.key.clone(),
            name: field.name.clone(),
            changes,
            old_key,
            settings,
        };
        let Some(before) = old.iter().find(|before| before.id == field.id) else {
            // One that is new and retired at once was never there for anybody.
            return (!field.retired).then(|| note(vec![Change::New], None, Vec::new()));
        };
        let settings = differing(field, before);
        let renamed = field.key != before.key;
        let other_kind = !before.shape.may_become(&field.shape);
        let changes: Vec<Change> = [
            (Change::Renamed, renamed),
            (Change::KindChanged, other_kind),
            (Change::Changed, !other_kind && !settings.is_empty()),
            (Change::Retired, field.retired && !before.retired),
            (Change::Restored, !field.retired && before.retired),
        ]
        .into_iter()
        .filter_map(|(change, is)| is.then_some(change))
        .collect();
        let old_key = renamed.then(|| before.key.clone());
        (!changes.is_empty()).then(|| note(changes, old_key, settings))
    });
    let place = |fields: &[DraftField], others: &[DraftField]| -> Vec<FieldId> {
        let known = |field: &&DraftField| others.iter().any(|other| other.id == field.id);
        fields.iter().filter(known).map(|field| field.id).collect()
    };
    (notes.collect(), place(new, old) != place(old, new))
}

#[derive(Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct TypeProblem {
    pub field: FieldId,
    pub key: String,
    pub name: String,
    /// `key`, `name`, `help`, `shape`, `localized` or the name of a setting.
    #[schema(example = "visible_when")]
    pub setting: &'static str,
    #[schema(example = "unknown_field")]
    pub problem: &'static str,
}

impl TypeProblem {
    pub(super) fn new(field: &DraftField, setting: &'static str, problem: &'static str) -> Self {
        Self {
            field: field.id,
            key: field.key.clone(),
            name: field.name.clone(),
            setting,
            problem,
        }
    }
}

pub struct Prepared {
    /// All types as they would be, with the texts of this one in their fixed form.
    pub schema: Schema,
    pub problems: Vec<TypeProblem>,
}

/// Puts the draft in the place of the type, and asks everything that needs no entry.
pub fn prepare(schema: &Schema, of: &ContentType, draft: &[DraftField]) -> Prepared {
    let component = of.kind == TypeKind::Component;
    let mut problems = Vec::new();
    let mut fields: Vec<Field> = Vec::with_capacity(draft.len());
    // Slots of fields further down count as well.
    let mut slots = of.clone();
    for given in draft {
        let before = of.fields.iter().find(|field| field.id == given.id);
        let mut wrong = |setting, problem| problems.push(TypeProblem::new(given, setting, problem));
        let key = match before {
            // Keys from before some words were refused stay.
            Some(before) if before.key == given.key => Ok(given.key.clone()),
            _ => shape::key(&given.key),
        };
        let key = key.unwrap_or_else(|problem| {
            wrong("key", problem);
            given.key.clone()
        });
        let name = fields::name(&given.name).unwrap_or_else(|problem| {
            wrong("name", problem);
            given.name.clone()
        });
        let help = sentence(&given.help).unwrap_or_else(|problem| {
            wrong("help", problem);
            given.help.clone()
        });
        let localized = given.localized && !component;
        if let Some(before) = before {
            // Translations keep the address that they had, so it cannot change sides.
            if matches!(before.shape, Shape::Slug {})
                && before.localized != localized
                && of.entries > 0
            {
                wrong("localized", "has_entries");
            }
        }
        let place = before.map_or_else(
            || Ok((stored::free_slot(&slots, &key), Vec::new())),
            |before| convert::moved(&slots, before, &key, &given.shape),
        );
        let (slot, earlier) = place.unwrap_or_else(|problem| {
            wrong("shape", problem);
            before.map_or_else(Default::default, |before| {
                (before.slot.clone(), before.earlier.clone())
            })
        });
        let field = Field {
            id: given.id,
            key,
            slot,
            earlier,
            name,
            help,
            shape: given.shape.clone(),
            required: given.required,
            localized,
            settings: given.settings.clone(),
            retired_at: given.retired.then(|| {
                let since = before.and_then(|before| before.retired_at);
                since.unwrap_or_else(OffsetDateTime::now_utc)
            }),
        };
        // Two fields of one draft never get the same new slot.
        slots.fields.push(field.clone());
        fields.push(field);
    }
    let mut merged = schema.clone();
    let mut new = ContentType {
        fields,
        ..of.clone()
    };
    merged.0.insert(of.key.clone(), new.clone());
    for (field, given) in new.fields.iter_mut().zip(draft) {
        let mut wrong = |setting, problem| problems.push(TypeProblem::new(given, setting, problem));
        if let Err(problem) = field.shape.check(&merged) {
            wrong("shape", problem);
        }
        for (setting, problem) in field.settings.check(&merged, &field.shape) {
            wrong(setting, problem);
        }
    }
    problems.extend(same_keys(&new, draft));
    let addresses = draft
        .iter()
        .filter(|field| matches!(field.shape, Shape::Slug {}));
    let others = addresses.skip(usize::from(!component));
    problems.extend(others.map(|field| TypeProblem::new(field, "shape", "one_slug")));
    for (field, setting, problem) in settings::apart(&new) {
        let given = draft.iter().find(|given| given.id == field.id);
        problems.extend(given.map(|given| TypeProblem::new(given, setting, problem)));
    }
    for (field, problem) in settings::conditions(&new) {
        let given = draft.iter().find(|given| given.id == field.id);
        problems.extend(given.map(|given| TypeProblem::new(given, "visible_when", problem)));
    }
    merged.0.insert(of.key.clone(), new);
    if let Err(problem) = merged.nests_well() {
        let field = deepest(&merged, &of.key, draft);
        problems.extend(field.map(|field| TypeProblem::new(field, "shape", problem)));
    }
    Prepared {
        schema: merged,
        problems,
    }
}

/// Fields that want the key of another one, each with who has it.
fn same_keys(new: &ContentType, draft: &[DraftField]) -> Vec<TypeProblem> {
    let mut problems = Vec::new();
    for (place, field) in new.fields.iter().enumerate() {
        let same = new.fields.iter().enumerate().find(|(other, found)| {
            // Of two alike, the one further down is asked to change. An active one gives way to a retired one.
            found.key == field.key
                && *other != place
                && (found.active() == field.active() && *other < place
                    || field.active() && !found.active())
        });
        if let (Some((_, found)), Some(given)) = (same, draft.get(place)) {
            let problem = if found.active() { "taken" } else { "retired" };
            problems.push(TypeProblem::new(given, "key", problem));
        }
    }
    problems
}

/// The field without which the components would fit into each other again.
fn deepest<'a>(merged: &Schema, key: &str, draft: &'a [DraftField]) -> Option<&'a DraftField> {
    let holding = || {
        let holding = |field: &&DraftField| !field.shape.components().is_empty();
        draft.iter().filter(holding)
    };
    let guilty = holding().find(|given| {
        let mut without = merged.clone();
        if let Some(of) = without.0.get_mut(key) {
            of.fields.retain(|field| field.id != given.id);
        }
        without.nests_well().is_ok()
    });
    guilty.or_else(|| holding().next())
}

/// Every type whose entries can hold this one, itself included.
pub fn holders<'a>(schema: &'a Schema, key: &str) -> Vec<&'a ContentType> {
    let holds = |of: &&ContentType| {
        let mut inside = BTreeSet::new();
        with_components(schema, &of.key, &mut inside);
        inside.contains(key)
    };
    schema.0.values().filter(holds).collect()
}

/// Fields that websites get today and would not get any more, by their slots.
pub fn newly_private(new: &ContentType, old: &ContentType) -> Vec<String> {
    let new = new.fields.iter().filter(|field| field.settings.private);
    let hidden = new.filter(|field| {
        let before = old.fields.iter().find(|before| before.id == field.id);
        before.is_some_and(|before| !before.settings.private)
    });
    let slots = hidden.flat_map(|field| field.slots());
    slots.map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::content::{
        settings::{Condition, Holds},
        shape::tests::*,
    };

    fn problems(
        schema: &Schema,
        key: &str,
        draft: &[DraftField],
    ) -> Vec<(String, &'static str, &'static str)> {
        let of = schema.get(key).unwrap();
        let found = prepare(schema, of, draft).problems.into_iter();
        found.map(|it| (it.key, it.setting, it.problem)).collect()
    }

    fn of(schema: &Schema, key: &str) -> Vec<DraftField> {
        fields_of(schema.get(key).unwrap())
    }

    #[test]
    fn a_draft_says_what_it_changes() {
        let schema = schema(vec![(
            "product",
            TypeKind::Collection,
            vec![
                field("title", text()),
                field("body", text()),
                field("note", text()),
            ],
        )]);
        let old = of(&schema, "product");
        assert_eq!(between(&old, &old), (Vec::new(), false));
        let mut new = old.clone();
        new[0].required = true;
        new[1].key = "details".to_owned();
        new[1].settings.private = true;
        new[2].retired = true;
        new.push((&field("sku", text())).into());
        new.swap(0, 1);
        let (notes, moved) = between(&new, &old);
        assert!(moved);
        let words: Vec<_> = notes
            .iter()
            .map(|note| {
                (
                    note.key.as_str(),
                    note.changes.as_slice(),
                    note.settings.join(" "),
                )
            })
            .collect();
        assert_eq!(
            words,
            [
                (
                    "details",
                    &[Change::Renamed, Change::Changed][..],
                    "private".to_owned()
                ),
                ("title", &[Change::Changed][..], "required".to_owned()),
                ("note", &[Change::Retired][..], String::new()),
                ("sku", &[Change::New][..], String::new()),
            ]
        );
        assert_eq!(notes[0].old_key.as_deref(), Some("body"));
        assert_eq!(problems(&schema, "product", &new), []);
    }

    #[test]
    fn two_fields_can_swap_their_names_and_keep_their_values() {
        let schema = schema(vec![(
            "product",
            TypeKind::Collection,
            vec![field("title", text()), field("intro", text())],
        )]);
        let mut new = of(&schema, "product");
        new[0].key = "intro".to_owned();
        new[1].key = "title".to_owned();
        // A field that takes the old name of another one gets a place of its own.
        new.push((&field("title_two", text())).into());
        let made = prepare(&schema, schema.get("product").unwrap(), &new);
        assert_eq!(made.problems, []);
        let slots = made.schema.get("product").unwrap().fields.iter();
        let slots: Vec<_> = slots.map(|field| field.slot.as_str()).collect();
        assert_eq!(slots, ["title", "intro", "title_two"]);
        new[0].key = "heading".to_owned();
        new[1].key = "lead".to_owned();
        new[2].key = "title".to_owned();
        let made = prepare(&schema, schema.get("product").unwrap(), &new);
        assert_eq!(
            made.schema.get("product").unwrap().fields[2].slot,
            "title_2"
        );
    }

    #[test]
    fn every_problem_is_found_at_once() {
        let schema = schema(vec![(
            "product",
            TypeKind::Collection,
            vec![
                field("title", text()),
                field("old", text()),
                field("price", Shape::YesNo {}),
            ],
        )]);
        let mut new = of(&schema, "product");
        new[0].name = String::new();
        new[1].retired = true;
        new[2].shape = Shape::Date {};
        let mut second: DraftField = (&field("title", text())).into();
        second.settings.visible_when = Some(Condition {
            field: "gone".to_owned(),
            is: Holds::Yes(true),
        });
        new.push(second);
        new.push((&field("old", text())).into());
        new.push((&field("constructor", text())).into());
        let found = problems(&schema, "product", &new);
        for wanted in [
            ("title", "name", "required"),
            ("price", "shape", "other_kind"),
            ("title", "key", "taken"),
            ("title", "visible_when", "unknown_field"),
            ("old", "key", "retired"),
            ("constructor", "key", "invalid_key"),
        ] {
            let there =
                |found: &(String, &str, &str)| (found.0.as_str(), found.1, found.2) == wanted;
            assert!(found.iter().any(there), "{wanted:?} in {found:?}");
        }
        assert_eq!(found.len(), 6, "{found:?}");
    }

    #[test]
    fn components_cannot_go_in_circles() {
        let holds = |key: &str| Shape::Component {
            component: key.to_owned(),
            many: false,
            fewest: None,
            most: None,
        };
        let schema = schema(vec![
            ("inner", TypeKind::Component, vec![field("words", text())]),
            (
                "outer",
                TypeKind::Component,
                vec![field("part", holds("inner"))],
            ),
            (
                "page",
                TypeKind::Collection,
                vec![field("top", holds("outer"))],
            ),
        ]);
        let mut new = of(&schema, "inner");
        new.push((&field("back", holds("outer"))).into());
        assert_eq!(
            problems(&schema, "inner", &new),
            [("back".to_owned(), "shape", "contains_itself")]
        );
        let all = holders(&schema, "inner");
        let all: Vec<_> = all.iter().map(|of| of.key.as_str()).collect();
        assert_eq!(all, ["inner", "outer", "page"]);
    }
}
