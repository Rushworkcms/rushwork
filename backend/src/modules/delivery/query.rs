//! Reads the part of an address behind the question mark. A word that we do not know is an error,
//! because a filter with a typing mistake would otherwise show everything.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use url::form_urlencoded;
use uuid::Uuid;

use super::dto::{InLanguage, Listing, Reading};
use crate::{
    error::Error,
    modules::content::{
        document,
        dto::{ContentType, Field},
        shape::Shape,
        values::Found,
    },
};

type Problem = (&'static str, &'static str);

pub struct Range {
    pub slot: String,
    pub least: Option<Value>,
    pub most: Option<Value>,
}

/// A field that an index is ready for.
pub struct Indexed {
    pub field: Uuid,
    /// Each language has its own value.
    pub own: bool,
    pub exact: Option<Uuid>,
    pub least: Option<Found>,
    pub most: Option<Found>,
}

impl Indexed {
    const fn new(field: &Field) -> Self {
        Self {
            field: field.id.0,
            own: field.localized,
            exact: None,
            least: None,
            most: None,
        }
    }
}

/// All but the indexed ones ask stored documents, so they hold slots and no keys.
pub struct Filters {
    /// The first one finds the entries. So one with an exact value comes before ranges.
    pub indexed: Vec<Indexed>,
    pub sort_indexed: Option<Indexed>,
    /// A document that every found one contains.
    pub equal: Value,
    pub ranges: Vec<Range>,
    pub sort: Option<String>,
    pub largest_first: bool,
}

fn pairs(query: Option<&str>) -> Result<BTreeMap<String, String>, Error> {
    let mut found = BTreeMap::new();
    for (name, value) in form_urlencoded::parse(query.unwrap_or_default().as_bytes()) {
        if found
            .insert(name.into_owned(), value.into_owned())
            .is_some()
        {
            return Err(refuse(("query", "twice")));
        }
    }
    Ok(found)
}

fn refuse(problem: Problem) -> Error {
    Error::InvalidFields(vec![problem])
}

fn number(
    pairs: &mut BTreeMap<String, String>,
    name: &'static str,
    normal: i64,
    allowed: std::ops::RangeInclusive<i64>,
) -> Result<i64, Error> {
    let Some(text) = pairs.remove(name) else {
        return Ok(normal);
    };
    let number = text.parse().ok().filter(|number| allowed.contains(number));
    number.ok_or_else(|| refuse((name, "out_of_range")))
}

fn reading(pairs: &mut BTreeMap<String, String>, of: &ContentType) -> Result<Reading, Error> {
    let include = number(pairs, "include", 0, 0..=3)?;
    Ok(Reading {
        language: pairs.remove("language"),
        include: u8::try_from(include).unwrap_or(0),
        fields: pairs
            .remove("fields")
            .map(|text| fields(&text, of))
            .transpose()?,
    })
}

/// A field that the type does not have here gives an error, and so does a private one. Nobody learns which it was.
fn fields(text: &str, of: &ContentType) -> Result<BTreeSet<String>, Error> {
    let keys = text.split(',').map(str::trim);
    keys.map(|key| {
        let field = public(of, key).ok_or_else(|| refuse(("fields", "unknown_field")))?;
        Ok(field.key.clone())
    })
    .collect()
}

fn nothing_left(pairs: &BTreeMap<String, String>) -> Result<(), Error> {
    if pairs.is_empty() {
        return Ok(());
    }
    Err(refuse(("query", "unknown")))
}

pub fn in_language(query: Option<&str>) -> Result<InLanguage, Error> {
    let mut pairs = pairs(query)?;
    let language = pairs.remove("language");
    nothing_left(&pairs)?;
    Ok(InLanguage { language })
}

pub fn one(query: Option<&str>, of: &ContentType) -> Result<Reading, Error> {
    let mut pairs = pairs(query)?;
    let reading = reading(&mut pairs, of)?;
    nothing_left(&pairs)?;
    Ok(reading)
}

fn public<'a>(of: &'a ContentType, key: &str) -> Option<&'a Field> {
    of.fields
        .iter()
        .find(|field| field.key == key && field.is_public())
}

/// Which fields have an index that is ready. For any other one every entry of the type is opened.
/// Values from before a change of kind are converted when they are read, and a query cannot do that.
fn indexed(field: &Field, order: bool, ready: &BTreeSet<Uuid>) -> Result<bool, Error> {
    if field.settings.filter && ready.contains(&field.id.0) {
        return Ok(true);
    }
    if field.earlier.is_empty() && !(order && matches!(field.shape, Shape::Decimal { .. })) {
        return Ok(false);
    }
    Err(Error::Conflict(
        "filter_not_ready",
        "Websites cannot filter or sort by this field yet. That works once its filter is prepared.",
    ))
}

/// Decimals are texts in a document, so only an index knows their order.
const fn has_order(field: &Field) -> bool {
    let filter = field.settings.filter;
    matches!(
        field.shape,
        Shape::Text { .. }
            | Shape::Slug {}
            | Shape::Number { .. }
            | Shape::YesNo {}
            | Shape::Date {}
            | Shape::DateTime {}
    ) || filter && matches!(field.shape, Shape::Decimal { .. })
}

pub fn many(
    query: Option<&str>,
    of: &ContentType,
    ready: &BTreeSet<Uuid>,
) -> Result<(Reading, Listing, Filters), Error> {
    let mut pairs = pairs(query)?;
    let reading = reading(&mut pairs, of)?;
    let listing = Listing {
        page: number(&mut pairs, "page", 1, 1..=1000)?,
        per_page: number(&mut pairs, "per_page", 20, 1..=100)?,
        sort: pairs.remove("sort"),
    };
    let sort = listing.sort.as_deref();
    let largest_first = sort.is_some_and(|sort| sort.starts_with('-'));
    let sort = sort.map(|sort| sort.trim_start_matches('-'));
    let sort = sort.map(|sort| {
        let field = public(of, sort).filter(|field| has_order(field));
        let field = field.ok_or_else(|| refuse(("sort", "unknown_field")))?;
        Ok::<_, Error>((field, indexed(field, true, ready)?))
    });
    let sort = sort.transpose()?;

    let mut equal = Map::new();
    let mut ranges: BTreeMap<String, Range> = BTreeMap::new();
    let mut found: BTreeMap<Uuid, Indexed> = BTreeMap::new();
    let mut used = BTreeSet::new();
    for (name, text) in &pairs {
        let Some(rest) = name.strip_prefix("where.") else {
            continue;
        };
        used.insert(name.clone());
        let (key, end) = match rest.split_once('.') {
            None => (rest, None),
            Some((key, end)) => (key, Some(end)),
        };
        let field = public(of, key).ok_or_else(|| refuse(("where", "unknown_field")))?;
        let by_index = indexed(field, end.is_some(), ready)?;
        let value = document::typed(&field.shape, text);
        let value = value.ok_or_else(|| refuse(("where", "wrong_kind")))?;
        if end.is_some() && !has_order(field) {
            return Err(refuse(("where", "wrong_kind")));
        }
        if by_index {
            let one = found
                .entry(field.id.0)
                .or_insert_with(|| Indexed::new(field));
            let value = Found::of(&field.shape, &value).ok_or(Error::Internal)?;
            match end {
                None => one.exact = Some(value.exact),
                Some("from") => one.least = Some(value),
                Some("to") => one.most = Some(value),
                Some(_) => return Err(refuse(("where", "unknown"))),
            }
            continue;
        }
        let Some(end) = end else {
            equal.insert(field.slot.clone(), contained(&field.shape, value));
            continue;
        };
        let range = ranges.entry(field.slot.clone()).or_insert_with(|| Range {
            slot: field.slot.clone(),
            least: None,
            most: None,
        });
        match end {
            "from" => range.least = Some(value),
            "to" => range.most = Some(value),
            _ => return Err(refuse(("where", "unknown"))),
        }
    }
    pairs.retain(|name, _| !used.contains(name));
    nothing_left(&pairs)?;
    let mut found: Vec<Indexed> = found.into_values().collect();
    found.sort_by_key(|one| one.exact.is_none());
    let by_index = |(field, by_index): (&Field, bool)| by_index.then(|| Indexed::new(field));
    let filters = Filters {
        indexed: found,
        sort_indexed: sort.and_then(by_index),
        equal: equal.into(),
        ranges: ranges.into_values().collect(),
        sort: sort.and_then(|(field, by_index)| (!by_index).then(|| field.slot.clone())),
        largest_first,
    };
    Ok((reading, listing, filters))
}

/// A field with several values is found by any one of them.
fn contained(shape: &Shape, value: Value) -> Value {
    match shape {
        Shape::Choice { many: true, .. }
        | Shape::Reference { many: true, .. }
        | Shape::Media { many: true, .. } => json!([value]),
        _ => value,
    }
}
