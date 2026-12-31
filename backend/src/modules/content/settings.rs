//! How a field behaves in the form of an entry, and who may see its value.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use utoipa::ToSchema;

use super::{
    document,
    dto::{ContentType, Field, TypeKind},
    kinds::Setting,
    shape::{Schema, Shape},
};

const LONGEST_UNIT: usize = 20;
const LONGEST_WORDS: usize = 80;
/// Each one costs a row for every value that is published.
const MOST_FILTERS: usize = 15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Width {
    #[default]
    Full,
    /// Two of them stand beside each other where there is room.
    Half,
}

/// What the other field has to hold.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum Holds {
    /// For a yes or no. An empty one counts as no.
    Yes(bool),
    /// For a choice: one of these options.
    Options(Vec<String>),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Condition {
    /// The API name of a yes or no, or of a choice, in the same type.
    #[schema(example = "on_sale")]
    pub field: String,
    pub is: Holds,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    /// The value of a new entry, in the form of this field.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>)]
    pub default: Option<Value>,
    /// An example inside the empty field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// Beside the value, such as `kg`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(example = "kg")]
    pub unit: Option<String>,
    /// Fields with the same one stand together below this heading.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "is_full")]
    pub width: Width,
    /// While it is hidden, it is not needed, and publishing leaves its value out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visible_when: Option<Condition>,
    /// Websites, keys, apps and webhooks never get it. Everyone who may read content in the Studio does.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// Websites can filter and sort by it, however many entries there are. At most 15 fields of a type.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub filter: bool,
    /// No two entries have the same value. In a field that differs by language, that is asked for each language.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unique: bool,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks for it")]
fn is_full(width: &Width) -> bool {
    *width == Width::Full
}

/// The setting, and what is wrong with it.
pub type Wrong = (&'static str, &'static str);

fn words(text: &mut Option<String>, longest: usize) -> Result<(), &'static str> {
    let Some(given) = text else { return Ok(()) };
    let short = given.trim().to_owned();
    if short.chars().count() > longest {
        return Err("too_long");
    }
    if !document::writable(&short, false) {
        return Err("invalid_name");
    }
    *text = Some(short).filter(|text| !text.is_empty());
    Ok(())
}

impl Settings {
    /// Everything that needs no other field. Brings the texts and the first value into their fixed form.
    pub fn check(&mut self, schema: &Schema, shape: &Shape) -> Vec<Wrong> {
        let mut wrong = Vec::new();
        let mut ask = |name: &'static str, answer: Result<(), &'static str>| {
            wrong.extend(answer.err().map(|problem| (name, problem)));
        };
        ask("placeholder", words(&mut self.placeholder, LONGEST_WORDS));
        ask("unit", words(&mut self.unit, LONGEST_UNIT));
        ask("section", words(&mut self.section, LONGEST_WORDS));
        let possible = shape.settings();
        for (name, setting, is_set) in [
            (
                "placeholder",
                Setting::Placeholder,
                self.placeholder.is_some(),
            ),
            ("unit", Setting::Unit, self.unit.is_some()),
            ("private", Setting::Private, self.private),
            (
                "visible_when",
                Setting::VisibleWhen,
                self.visible_when.is_some(),
            ),
            ("default", Setting::Default, self.default.is_some()),
            ("filter", Setting::Filter, self.filter),
            ("unique", Setting::Unique, self.unique),
        ] {
            if is_set && !possible.contains(&setting) {
                ask(name, Err("not_possible"));
            }
        }
        if let Some(value) = self
            .default
            .as_ref()
            .filter(|_| shape.can_start_with_a_value())
        {
            match document::value(schema, shape, value) {
                Ok(value) => self.default = value,
                Err(problem) => ask("default", Err(problem)),
            }
        }
        wrong
    }
}

/// Fields with a setting that makes no sense beside the others of the type or of the field.
pub fn apart(of: &ContentType) -> Vec<(&Field, &'static str, &'static str)> {
    let mut wrong = Vec::new();
    let mut filters = 0;
    for field in of.fields.iter().filter(|field| field.active()) {
        let settings = &field.settings;
        let inside = of.kind == TypeKind::Component;
        filters += usize::from(settings.filter);
        for (name, is_set, problem) in [
            ("filter", settings.filter && inside, "not_in_components"),
            ("unique", settings.unique && inside, "not_in_components"),
            ("filter", settings.filter && settings.private, "private"),
            (
                "filter",
                settings.filter && filters > MOST_FILTERS,
                "too_many_filters",
            ),
            (
                "unique",
                settings.unique && settings.default.is_some(),
                "has_default",
            ),
        ] {
            if is_set {
                wrong.push((field, name, problem));
            }
        }
    }
    wrong
}

/// The conditions of this type that cannot work, each with its field.
pub fn conditions(of: &ContentType) -> Vec<(&Field, &'static str)> {
    let mut wrong = Vec::new();
    let active = || of.fields.iter().filter(|field| field.active());
    for field in active() {
        let Some(condition) = &field.settings.visible_when else {
            continue;
        };
        let other = active().find(|other| other.key == condition.field);
        let answer = match other {
            None => Err("unknown_field"),
            Some(other) if other.id == field.id => Err("not_possible"),
            Some(other) if other.settings.visible_when.is_some() => Err("chain"),
            Some(other) if other.localized != field.localized => Err("other_language"),
            // Websites would learn the private value from whether they get the field (ASVS 8.2.3).
            Some(other) if other.settings.private && !field.settings.private => Err("private"),
            Some(other) => match (&other.shape, &condition.is) {
                (Shape::YesNo {}, Holds::Yes(_)) => Ok(()),
                (Shape::Choice { options, .. }, Holds::Options(wanted)) => {
                    let known = |key: &String| options.iter().any(|option| option.key == *key);
                    let fine = !wanted.is_empty() && wanted.iter().all(known);
                    fine.then_some(()).ok_or("unknown_option")
                }
                _ => Err("not_possible"),
            },
        };
        wrong.extend(answer.err().map(|problem| (field, problem)));
    }
    wrong
}

impl Field {
    /// Whether this document needs and shows it. `name` says under which name the document holds a field.
    pub fn is_shown(
        &self,
        of: &ContentType,
        document: &Map<String, Value>,
        name: fn(&Field) -> &str,
    ) -> bool {
        let Some(condition) = &self.settings.visible_when else {
            return true;
        };
        let other = of.fields.iter().find(|other| other.key == condition.field);
        let Some(other) = other else { return true };
        let value = document.get(name(other));
        match &condition.is {
            Holds::Yes(wanted) => value.and_then(Value::as_bool).unwrap_or(false) == *wanted,
            Holds::Options(wanted) => {
                let chosen = |value: &Value| {
                    let value = value.as_str();
                    value.is_some_and(|value| wanted.iter().any(|key| key == value))
                };
                match value {
                    Some(Value::Array(values)) => values.iter().any(chosen),
                    Some(value) => chosen(value),
                    None => false,
                }
            }
        }
    }

    /// Whether websites may get it at all.
    pub fn is_public(&self) -> bool {
        self.active() && !self.settings.private
    }
}
