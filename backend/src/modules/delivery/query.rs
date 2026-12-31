//! Reads the part of an address behind the question mark. A word that we do not know is an error,
//! because a filter with a typing mistake would otherwise show everything.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};
use url::form_urlencoded;

use super::dto::{InLanguage, Listing, Reading};
use crate::{
    error::Error,
    modules::content::{
        document,
        dto::{ContentType, Field},
        shape::Shape,
    },
};

type Problem = (&'static str, &'static str);

pub struct Range {
    pub slot: String,
    pub least: Option<Value>,
    pub most: Option<Value>,
}

/// All of it asks stored documents, so it holds slots and no keys.
pub struct Filters {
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

/// Values from before a change of kind are converted when they are read, and a query cannot do that.
fn ready(field: &Field) -> Result<&Field, Error> {
    if field.earlier.is_empty() {
        return Ok(field);
    }
    Err(Error::Conflict(
        "filter_not_ready",
        "This field got another kind, so websites cannot filter or sort by it yet.",
    ))
}

const fn has_order(shape: &Shape) -> bool {
    matches!(
        shape,
        Shape::Text { .. }
            | Shape::Slug {}
            | Shape::Number { .. }
            | Shape::YesNo {}
            | Shape::Date {}
            | Shape::DateTime {}
    )
}

pub fn many(query: Option<&str>, of: &ContentType) -> Result<(Reading, Listing, Filters), Error> {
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
        let field = public(of, sort).filter(|field| has_order(&field.shape));
        ready(field.ok_or_else(|| refuse(("sort", "unknown_field")))?)
    });
    let sort = sort.transpose()?;

    let mut equal = Map::new();
    let mut ranges: BTreeMap<String, Range> = BTreeMap::new();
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
        let field = ready(field)?;
        let value = document::typed(&field.shape, text);
        let value = value.ok_or_else(|| refuse(("where", "wrong_kind")))?;
        let Some(end) = end else {
            equal.insert(field.slot.clone(), contained(&field.shape, value));
            continue;
        };
        if !has_order(&field.shape) {
            return Err(refuse(("where", "wrong_kind")));
        }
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
    let filters = Filters {
        equal: equal.into(),
        ranges: ranges.into_values().collect(),
        sort: sort.map(|field| field.slot.clone()),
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
