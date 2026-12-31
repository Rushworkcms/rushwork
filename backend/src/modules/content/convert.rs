//! What an earlier value reads as after its field got another kind. No entry is rewritten for that:
//! the value stays under its earlier slot, and is converted each time somebody reads it.

use std::borrow::Cow;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use utoipa::ToSchema;

use super::{
    decimal,
    document::{self, Fault},
    dto::{ContentType, Field},
    rich_text::{Text, TextForm},
    shape::Shape,
    stored,
};

/// How many earlier kinds a field remembers. With one more, values from before the first change would be lost.
const MOST_EARLIER: usize = 5;
/// Where the one part of a component stands once there can be several.
const FIRST: &str = "first";

/// Where the values of a field were before its kind changed, and what they are.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Earlier {
    pub slot: String,
    pub shape: Shape,
}

/// A change of kind that keeps the values.
pub struct Way {
    from: &'static str,
    to: &'static str,
    /// For kinds that take one value or several: what it is after the change.
    many: Option<bool>,
    explanation: &'static str,
    loses: bool,
}

const FITS: &str = "Every value fits.";
const SEVERAL: &str = "Every value fits, as a list of one.";
const FIRST_ONLY: &str = "Only the first of several values is shown.";

const fn way(
    from: &'static str,
    to: &'static str,
    many: Option<bool>,
    explanation: &'static str,
) -> Way {
    Way {
        from,
        to,
        many,
        explanation,
        loses: false,
    }
}

const fn losing(way: Way) -> Way {
    Way { loses: true, ..way }
}

const WAYS: [Way; 20] = [
    way("text", "long_text", None, FITS),
    way(
        "text",
        "number",
        None,
        "Fits where the whole text is a number.",
    ),
    way(
        "text",
        "decimal",
        None,
        "Fits where the whole text is a number, with no more places than you allow.",
    ),
    way(
        "text",
        "date",
        None,
        "Fits where the whole text is a day, such as 2026-12-29.",
    ),
    way(
        "text",
        "choice",
        Some(false),
        "Fits where the text is the name or the API name of an option.",
    ),
    way(
        "long_text",
        "rich_text",
        None,
        "Every value fits. An empty line starts a new text block.",
    ),
    losing(way(
        "rich_text",
        "long_text",
        None,
        "Headings, lists, tables and links become plain text. Pictures are left out.",
    )),
    way(
        "number",
        "decimal",
        None,
        "Keeps every digit. Values with more places than you allow read as empty.",
    ),
    way("number", "text", None, FITS),
    way(
        "date",
        "date_time",
        None,
        "Every value fits, as midnight in UTC.",
    ),
    way(
        "date_time",
        "date",
        None,
        "Every value fits, as the day in UTC. The time is not shown.",
    ),
    way(
        "yes_no",
        "text",
        None,
        "Every value fits, as true or false.",
    ),
    way("choice", "choice", Some(true), SEVERAL),
    losing(way("choice", "choice", Some(false), FIRST_ONLY)),
    way("reference", "reference", Some(true), SEVERAL),
    losing(way("reference", "reference", Some(false), FIRST_ONLY)),
    way("media", "media", Some(true), SEVERAL),
    losing(way("media", "media", Some(false), FIRST_ONLY)),
    way("component", "component", Some(true), SEVERAL),
    losing(way("component", "component", Some(false), FIRST_ONLY)),
];

/// A kind that a field can get later without losing its values.
#[derive(Serialize, ToSchema)]
pub struct Conversion {
    #[schema(example = "decimal")]
    pub kind: &'static str,
    /// Only where the kind stays the same, and the field takes several values or one from then on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub many: Option<bool>,
    /// What happens to the values that are there.
    pub explanation: &'static str,
    /// A part of some values is no longer shown. Ask the person first.
    pub loses: bool,
}

pub fn conversions(kind: &str) -> Vec<Conversion> {
    let ways = WAYS.iter().filter(|way| way.from == kind);
    ways.map(|way| Conversion {
        kind: way.to,
        many: way.many,
        explanation: way.explanation,
        loses: way.loses,
    })
    .collect()
}

fn allowed(from: &Shape, to: &Shape) -> bool {
    let (kind, many) = from.word();
    let (other, now) = to.word();
    let known =
        |way: &Way| way.from == kind && way.to == other && (way.many.is_none() || way.many == now);
    let fine = match (from, to) {
        // The earlier form of texts is only there for fields that already have it.
        (_, Shape::RichText(rules)) => rules.form() != TextForm::Earlier,
        (Shape::Component { component, .. }, Shape::Component { component: new, .. }) => {
            component == new
        }
        _ => true,
    };
    fine && (kind != other || many != now) && WAYS.iter().any(known)
}

/// Where the values of a field are after its shape changes, and where they were before.
pub fn moved(
    of: &ContentType,
    before: &Field,
    key: &str,
    new: &Shape,
) -> Result<(String, Vec<Earlier>), &'static str> {
    let mut earlier = before.earlier.clone();
    if before.shape.may_become(new) {
        return Ok((before.slot.clone(), earlier));
    }
    // Back to a kind that it had: those values never went away.
    let back = earlier.iter().position(|one| one.shape.may_become(new));
    let slot = match back {
        Some(place) => earlier.remove(place).slot,
        None if allowed(&before.shape, new) => stored::free_slot(of, key),
        None => return Err("other_kind"),
    };
    earlier.insert(
        0,
        Earlier {
            slot: before.slot.clone(),
            shape: before.shape.clone(),
        },
    );
    if earlier.len() > MOST_EARLIER {
        return Err("too_many_kinds");
    }
    Ok((slot, earlier))
}

fn number(text: &str) -> Option<Value> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let plain = |letter: char| letter.is_ascii_digit() || letter == '.';
    let whole = digits.split('.').all(|part| !part.is_empty());
    if !digits.chars().all(plain) || !whole {
        return None;
    }
    if let Ok(number) = text.parse::<i64>() {
        return Some(number.into());
    }
    let number = text.parse::<f64>().ok().filter(|number| number.is_finite());
    number.map(Value::from)
}

/// Without an exponent, whatever its size.
fn digits(value: &Value) -> Option<String> {
    let whole = value.as_i64().map(|number| number.to_string());
    whole.or_else(|| value.as_f64().map(|number| number.to_string()))
}

/// `None` when no change leads from one shape to the other.
fn step(from: &Shape, to: &Shape, value: &Value) -> Option<Result<Value, Fault>> {
    if from.may_become(to) {
        return Some(Ok(value.clone()));
    }
    if !allowed(from, to) {
        return None;
    }
    let text = value.as_str().map(str::trim);
    let decimal = |text: &str, places: u8| match decimal::parse(text, places) {
        Ok(number) => Ok(decimal::write(number, places).into()),
        Err("too_many_places") => Err(Fault::new("too_many_places", places)),
        Err(problem) => Err(problem.into()),
    };
    let done: Option<Result<Value, Fault>> = match (from, to) {
        (Shape::Text { .. }, Shape::LongText { .. }) => text.map(|text| Ok(text.into())),
        (Shape::Text { .. }, Shape::Number { .. }) => {
            text.map(|text| number(text).ok_or_else(|| "wrong_kind".into()))
        }
        (Shape::Text { .. }, Shape::Decimal { places, .. }) => {
            text.map(|text| decimal(text, *places))
        }
        (Shape::Text { .. }, Shape::Date {}) => text.map(|text| {
            let day = document::date(text).map(Value::from);
            day.ok_or_else(|| "invalid_date".into())
        }),
        (Shape::Text { .. }, Shape::Choice { options, .. }) => text.map(|text| {
            let by_key = options.iter().find(|option| option.key == text);
            let found = by_key.or_else(|| options.iter().find(|option| option.name == text));
            let found = found.map(|option| Value::from(option.key.as_str()));
            found.ok_or_else(|| "unknown_option".into())
        }),
        (Shape::LongText { .. }, Shape::RichText(_)) => {
            text.map(|text| Ok(Text::of_lines(text).to_value()))
        }
        (Shape::RichText(_), Shape::LongText { .. }) => Some(Ok(Text::read(value).plain().into())),
        (Shape::Number { .. }, Shape::Decimal { places, .. }) => {
            digits(value).map(|text| decimal(&text, *places))
        }
        (Shape::Number { .. }, Shape::Text { .. }) => digits(value).map(|text| Ok(text.into())),
        (Shape::Date {}, Shape::DateTime {}) => {
            text.map(|day| Ok(format!("{day}T00:00:00Z").into()))
        }
        // It is stored in UTC, so the day is its first ten letters.
        (Shape::DateTime {}, Shape::Date {}) => text
            .and_then(|moment| moment.get(..10))
            .map(|day| Ok(day.into())),
        (Shape::YesNo {}, Shape::Text { .. }) => {
            value.as_bool().map(|yes| Ok(yes.to_string().into()))
        }
        _ => match value.as_array() {
            Some(values) => values.first().cloned().map(Ok),
            None => Some(Ok(list_of(value))),
        },
    };
    Some(done.unwrap_or_else(|| Err("wrong_kind".into())))
}

fn list_of(value: &Value) -> Value {
    let mut value = value.clone();
    if let Some(part) = value.as_object_mut() {
        part.entry("_key").or_insert_with(|| FIRST.into());
    }
    json!([value])
}

/// Straight to the new shape, or by way of the shapes that the field had in between.
fn through(between: &[Earlier], from: &Shape, to: &Shape, value: &Value) -> Result<Value, Fault> {
    let mut fault = match step(from, to, value) {
        Some(Ok(value)) => return Ok(value),
        Some(Err(fault)) => Some(fault),
        None => None,
    };
    for (place, stop) in between.iter().enumerate() {
        let Some(Ok(value)) = step(from, &stop.shape, value) else {
            continue;
        };
        let rest = between.get(..place).unwrap_or_default();
        match through(rest, &stop.shape, to, &value) {
            Ok(value) => return Ok(value),
            Err(other) => fault = fault.or(Some(other)),
        }
    }
    Err(fault.unwrap_or_else(|| "wrong_kind".into()))
}

/// The slot of an earlier value, the value itself, and what the kind of today reads of it.
type Before<'a> = (&'a str, &'a Value, Result<Value, Fault>);

/// `None` when the field was written or emptied after its last change of kind, or never had a value.
pub fn before_change<'a>(field: &'a Field, values: &'a Map<String, Value>) -> Option<Before<'a>> {
    if field.earlier.is_empty() || values.contains_key(&field.slot) {
        return None;
    }
    let mut all = field.earlier.iter().enumerate();
    let (place, one, value) =
        all.find_map(|(place, one)| Some((place, one, values.get(&one.slot)?)))?;
    if value.is_null() {
        return None;
    }
    let between = field.earlier.get(..place).unwrap_or_default();
    let read = through(between, &one.shape, &field.shape, value);
    Some((&one.slot, value, read))
}

/// What a stored document has for a field. The names in the document are slots.
pub enum Held<'a> {
    Nothing,
    Value(Cow<'a, Value>),
    /// Kept from an earlier kind. The field reads as empty.
    Unfit(&'a Value, Fault),
}

pub fn held<'a>(field: &'a Field, values: &'a Map<String, Value>) -> Held<'a> {
    match (values.get(&field.slot), before_change(field, values)) {
        (Some(value), _) if !value.is_null() => Held::Value(Cow::Borrowed(value)),
        (_, Some((_, _, Ok(value)))) => Held::Value(Cow::Owned(value)),
        (_, Some((_, value, Err(fault)))) => Held::Unfit(value, fault),
        _ => Held::Nothing,
    }
}

/// The document as if every value had been written for the kinds of today. Parts of it are left as they are.
pub fn present<'a>(
    of: &ContentType,
    values: &'a Map<String, Value>,
) -> Cow<'a, Map<String, Value>> {
    if of.fields.iter().all(|field| field.earlier.is_empty()) {
        return Cow::Borrowed(values);
    }
    let mut done = values.clone();
    for field in of.fields.iter().filter(|field| !field.earlier.is_empty()) {
        for slot in field.slots() {
            done.remove(slot);
        }
        if let Held::Value(value) = held(field, values) {
            done.insert(field.slot.clone(), value.into_owned());
        }
    }
    Cow::Owned(done)
}

impl Field {
    /// Every name under which documents hold its values.
    pub fn slots(&self) -> impl Iterator<Item = &str> {
        let earlier = self.earlier.iter().map(|one| one.slot.as_str());
        std::iter::once(self.slot.as_str()).chain(earlier)
    }
}
