//! Checks a document against the shape of its type. What comes out holds only known fields in one fixed form.

use std::collections::BTreeSet;

use serde::Serialize;
use serde_json::{Map, Value};
use time::{Date, OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    dto::{ContentType, Field},
    rich_text,
    shape::{LONGEST_LONG_TEXT, LONGEST_TEXT, Schema, Shape},
};
use crate::modules::media::dto::MediaKind;

const MOST_IN_A_LIST: usize = 200;
const TITLE: usize = 200;
const MOST_PROBLEMS: usize = 50;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, ToSchema)]
pub struct Problem {
    /// Keys of fields and blocks with `/` between them.
    #[schema(example = "sections/a1b2c3/headline")]
    pub path: String,
    #[schema(example = "required")]
    pub problem: &'static str,
}

/// An entry that a document points to, and the types it may have there.
pub struct Reference {
    pub path: String,
    pub target: Uuid,
    pub types: Vec<String>,
}

/// A file that a document shows, and the kinds it may have there.
pub struct Shown {
    pub path: String,
    pub target: Uuid,
    pub kinds: Vec<MediaKind>,
}

pub struct Checked {
    pub document: Map<String, Value>,
    pub references: Vec<Reference>,
    pub media: Vec<Shown>,
    pub title: Option<String>,
    /// The path of the address field, and its value.
    pub slug: Option<(String, String)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Unfinished work is fine.
    Save,
    /// Everything that is required must be there.
    Publish,
}

/// Without characters that no keyboard types and no database takes.
pub fn writable(text: &str, lines: bool) -> bool {
    text.chars()
        .all(|letter| !letter.is_control() || letter == '\t' || (lines && letter == '\n'))
}

struct Check<'a> {
    schema: &'a Schema,
    purpose: Purpose,
    path: Vec<String>,
    problems: Vec<Problem>,
    references: Vec<Reference>,
    media: Vec<Shown>,
}

/// `main` is true for the main language, which also holds the values that all languages share.
pub fn check(
    schema: &Schema,
    of: &ContentType,
    document: &Map<String, Value>,
    main: bool,
    purpose: Purpose,
) -> Result<Checked, Vec<Problem>> {
    let mut check = Check {
        schema,
        purpose,
        path: Vec::new(),
        problems: Vec::new(),
        references: Vec::new(),
        media: Vec::new(),
    };
    let here = |field: &Field| main || field.localized;
    let document = check.fields(of, document, &here);
    if !check.problems.is_empty() {
        check.problems.truncate(MOST_PROBLEMS);
        return Err(check.problems);
    }
    let text = |field: Option<&Field>| {
        let field = field?;
        let value = document.get(&field.key)?.as_str()?;
        Some((field.key.clone(), value.to_owned()))
    };
    let first = |kind: fn(&Shape) -> bool| {
        of.fields
            .iter()
            .find(|field| field.active() && kind(&field.shape))
    };
    let title = text(first(|shape| matches!(shape, Shape::Text { .. })));
    let slug = text(first(|shape| matches!(shape, Shape::Slug {})));
    Ok(Checked {
        references: check.references,
        media: check.media,
        title: title.map(|(_, title)| title.chars().take(TITLE).collect()),
        slug,
        document,
    })
}

impl Check<'_> {
    fn problem(&mut self, problem: &'static str) {
        self.problems.push(Problem {
            path: self.path.join("/"),
            problem,
        });
    }

    fn at<T>(&mut self, part: &str, work: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(part.to_owned());
        let done = work(self);
        self.path.pop();
        done
    }

    fn fields(
        &mut self,
        of: &ContentType,
        given: &Map<String, Value>,
        here: &dyn Fn(&Field) -> bool,
    ) -> Map<String, Value> {
        for name in given.keys().filter(|name| !name.starts_with('_')) {
            match of.fields.iter().find(|field| field.key == *name) {
                None => self.at(name, |check| check.problem("unknown_field")),
                Some(field) if !here(field) => {
                    self.at(name, |check| check.problem("main_language_only"));
                }
                Some(_) => {}
            }
        }
        let mut done = Map::new();
        for field in of.fields.iter().filter(|field| here(field)) {
            let value = self.at(&field.key, |check| {
                let value = given
                    .get(&field.key)
                    .and_then(|value| check.value(&field.shape, value));
                let needed = field.required && field.active() && check.purpose == Purpose::Publish;
                // Only what is empty is missing. What is wrong has its own problem already.
                if needed && value.is_none() && !check.reported() {
                    check.problem("required");
                }
                value
            });
            if let Some(value) = value {
                done.insert(field.key.clone(), value);
            }
        }
        done
    }

    fn reported(&self) -> bool {
        let here = self.path.join("/");
        self.problems
            .iter()
            .any(|problem| problem.path.starts_with(&here))
    }

    /// The value in its fixed form. `None` when it is empty or wrong.
    fn value(&mut self, shape: &Shape, value: &Value) -> Option<Value> {
        if value.is_null() {
            return None;
        }
        match self.known(shape, value) {
            Ok(value) => value,
            Err(problem) => {
                self.problem(problem);
                None
            }
        }
    }

    fn known(&mut self, shape: &Shape, value: &Value) -> Result<Option<Value>, &'static str> {
        const WRONG: &str = "wrong_kind";
        let text = || value.as_str().map(str::trim).ok_or(WRONG);
        let filled = |text: String| (!text.is_empty()).then(|| Value::from(text));
        Ok(match shape {
            Shape::Text { longest } => {
                let text = text()?;
                limit(text, longest.unwrap_or(LONGEST_TEXT))?;
                writable(text, false)
                    .then(|| filled(text.to_owned()))
                    .ok_or("invalid_characters")?
            }
            Shape::LongText { longest } => {
                let text = value.as_str().ok_or(WRONG)?.replace("\r\n", "\n");
                let text = text.trim_end();
                limit(text, longest.unwrap_or(LONGEST_LONG_TEXT))?;
                writable(text, true)
                    .then(|| filled(text.to_owned()))
                    .ok_or("invalid_characters")?
            }
            Shape::RichText {} => rich_text::clean(value)?,
            Shape::Slug {} => match text()? {
                "" => None,
                text => Some(slug(text)?.into()),
            },
            Shape::Number { whole, least, most } => {
                let number = value.as_f64().ok_or(WRONG)?;
                if *whole && number.fract() != 0.0 {
                    return Err("not_whole");
                }
                if least.is_some_and(|least| number < least) {
                    return Err("too_small");
                }
                if most.is_some_and(|most| number > most) {
                    return Err("too_big");
                }
                Some(value.clone())
            }
            Shape::YesNo {} => Some(value.as_bool().ok_or(WRONG)?.into()),
            Shape::Date {} => match text()? {
                "" => None,
                text => Some(date(text).ok_or("invalid_date")?.into()),
            },
            Shape::DateTime {} => match text()? {
                "" => None,
                text => Some(moment(text).ok_or("invalid_date")?.into()),
            },
            Shape::Choice { options, many } => self.words(value, *many, &mut |_, word| {
                options
                    .iter()
                    .any(|option| option.key == word)
                    .then(|| word.to_owned())
                    .ok_or("unknown_option")
            })?,
            Shape::Link {} => match text()? {
                "" => None,
                text => Some(rich_text::link(text)?.into()),
            },
            Shape::Reference { types, many } => self.words(value, *many, &mut |check, word| {
                let target: Uuid = word.parse().map_err(|_| "unknown_entry")?;
                let path = check.path.join("/");
                check.references.push(Reference {
                    path,
                    target,
                    types: types.clone(),
                });
                Ok(target.to_string())
            })?,
            Shape::Media { kinds, many } => self.words(value, *many, &mut |check, word| {
                let target: Uuid = word.parse().map_err(|_| "unknown_file")?;
                let path = check.path.join("/");
                check.media.push(Shown {
                    path,
                    target,
                    kinds: kinds.clone(),
                });
                Ok(target.to_string())
            })?,
            Shape::Component { component, many } => {
                let allowed = std::slice::from_ref(component);
                if *many {
                    self.list(allowed, value)?
                } else {
                    Some(self.component(allowed, value, false)?.1)
                }
            }
            Shape::Blocks { components } => self.list(components, value)?,
        })
    }

    /// One word, or a list of different words.
    fn words(
        &mut self,
        value: &Value,
        many: bool,
        read: &mut dyn FnMut(&mut Self, &str) -> Result<String, &'static str>,
    ) -> Result<Option<Value>, &'static str> {
        let word = |value: &Value| value.as_str().map(str::to_owned).ok_or("wrong_kind");
        if !many {
            let word = word(value)?;
            return if word.is_empty() {
                Ok(None)
            } else {
                Ok(Some(read(self, &word)?.into()))
            };
        }
        let given = value.as_array().ok_or("wrong_kind")?;
        if given.len() > MOST_IN_A_LIST {
            return Err("too_many");
        }
        let mut seen = BTreeSet::new();
        let mut done = Vec::new();
        for value in given {
            let word = read(self, &word(value)?)?;
            if seen.insert(word.clone()) {
                done.push(Value::from(word));
            }
        }
        Ok((!done.is_empty()).then(|| done.into()))
    }

    fn list(&mut self, allowed: &[String], value: &Value) -> Result<Option<Value>, &'static str> {
        let given = value.as_array().ok_or("wrong_kind")?;
        if given.len() > MOST_IN_A_LIST {
            return Err("too_many");
        }
        let mut keys = BTreeSet::new();
        let mut done = Vec::new();
        for value in given {
            let (key, value) = self.component(allowed, value, true)?;
            if !keys.insert(key) {
                return Err("same_key");
            }
            done.push(value);
        }
        Ok((!done.is_empty()).then(|| done.into()))
    }

    /// `_type` names the component. In a list, `_key` names the place, and stays the same when the block moves.
    fn component(
        &mut self,
        allowed: &[String],
        value: &Value,
        listed: bool,
    ) -> Result<(String, Value), &'static str> {
        let given = value.as_object().ok_or("wrong_kind")?;
        let schema = self.schema;
        let name = match (given.get("_type").and_then(Value::as_str), allowed) {
            (Some(name), _) if allowed.iter().any(|known| known == name) => name,
            (None, [only]) => only,
            _ => return Err("unknown_type"),
        };
        let of = schema.get(name).ok_or("unknown_type")?;
        let key = match given.get("_key").and_then(Value::as_str) {
            Some(key) => block_key(key)?,
            None => fresh_key(),
        };
        let place = listed.then_some(key.as_str());
        let everywhere = |_: &Field| true;
        let mut done = match place {
            Some(place) => self.at(place, |check| check.fields(of, given, &everywhere)),
            None => self.fields(of, given, &everywhere),
        };
        done.insert("_type".to_owned(), name.into());
        if listed {
            done.insert("_key".to_owned(), key.clone().into());
        }
        Ok((key, done.into()))
    }
}

fn block_key(key: &str) -> Result<String, &'static str> {
    let fits = (1..=40).contains(&key.len())
        && key
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-');
    fits.then(|| key.to_owned()).ok_or("invalid_key")
}

fn fresh_key() -> String {
    let id = Uuid::now_v7().simple().to_string();
    id.chars().skip(20).collect()
}

fn limit(text: &str, longest: u32) -> Result<(), &'static str> {
    let fits = u32::try_from(text.chars().count()).is_ok_and(|length| length <= longest);
    fits.then_some(()).ok_or("too_long")
}

/// Small letters of any alphabet and digits, with single hyphens between them.
fn slug(text: &str) -> Result<String, &'static str> {
    limit(text, 100)?;
    let parts = text.split('-').all(|part| {
        !part.is_empty()
            && part
                .chars()
                .all(|letter| letter.is_alphanumeric() && !letter.is_uppercase())
    });
    parts.then(|| text.to_owned()).ok_or("invalid_slug")
}

/// One value from the address of a request, in the form that documents hold. `None` when it cannot be one.
pub fn typed(shape: &Shape, text: &str) -> Option<Value> {
    Some(match shape {
        Shape::Number { .. } => text.parse::<f64>().ok().filter(|n| n.is_finite())?.into(),
        Shape::YesNo {} => text.parse::<bool>().ok()?.into(),
        Shape::Date {} => date(text)?.into(),
        Shape::DateTime {} => moment(text)?.into(),
        Shape::Text { .. }
        | Shape::Slug {}
        | Shape::Link {}
        | Shape::Choice { .. }
        | Shape::Reference { .. }
        | Shape::Media { .. } => text.into(),
        Shape::LongText { .. }
        | Shape::RichText {}
        | Shape::Component { .. }
        | Shape::Blocks { .. } => return None,
    })
}

fn date(text: &str) -> Option<String> {
    let format = time::macros::format_description!("[year]-[month]-[day]");
    Date::parse(text, format).ok()?;
    Some(text.to_owned())
}

fn moment(text: &str) -> Option<String> {
    let moment = OffsetDateTime::parse(text, &Rfc3339).ok()?;
    moment.to_offset(UtcOffset::UTC).format(&Rfc3339).ok()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::{
        dto::TypeKind,
        shape::{
            Choice,
            tests::{field, schema},
        },
    };
    use super::*;

    fn example() -> Schema {
        let text = || Shape::Text { longest: Some(10) };
        let mut headline = field("headline", text());
        headline.required = true;
        headline.localized = true;
        let mut quote = field("quote", text());
        quote.required = true;
        let mut old = field("old", text());
        old.retired_at = Some(OffsetDateTime::UNIX_EPOCH);
        old.required = true;
        let emphasis = Shape::Choice {
            options: vec![Choice {
                key: "strong".to_owned(),
                name: "Strong".to_owned(),
            }],
            many: false,
        };
        let related = Shape::Reference {
            types: vec!["article".to_owned()],
            many: true,
        };
        let sections = Shape::Blocks {
            components: vec!["quote".to_owned()],
        };
        schema(vec![
            (
                "article",
                TypeKind::Collection,
                vec![
                    headline,
                    field("address", Shape::Slug {}),
                    field(
                        "price",
                        Shape::Number {
                            whole: true,
                            least: Some(0.0),
                            most: Some(9.0),
                        },
                    ),
                    field("day", Shape::Date {}),
                    field("moment", Shape::DateTime {}),
                    field("related", related),
                    field("sections", sections),
                    old,
                ],
            ),
            (
                "quote",
                TypeKind::Component,
                vec![quote, field("emphasis", emphasis)],
            ),
        ])
    }

    fn run(
        document: Value,
        main: bool,
        purpose: Purpose,
    ) -> Result<Checked, Vec<(String, &'static str)>> {
        let schema = example();
        let of = schema.get("article").unwrap();
        check(&schema, of, document.as_object().unwrap(), main, purpose).map_err(|problems| {
            problems
                .into_iter()
                .map(|found| (found.path, found.problem))
                .collect()
        })
    }

    #[test]
    fn a_good_document_gets_one_fixed_form() {
        let other = Uuid::now_v7();
        let given = json!({
            "headline": "  Hello ", "address": "hello-wörld", "price": 3, "day": "2026-12-29",
            "moment": "2026-12-29T10:00:00+02:00", "related": [other, other], "old": "kept",
            "sections": [{ "_type": "quote", "_key": "a1", "quote": "Yes", "emphasis": "strong" }, { "_type": "quote" }],
        });
        let done = run(given, true, Purpose::Save).ok().unwrap();
        assert_eq!(done.title.as_deref(), Some("Hello"));
        assert_eq!(done.slug.unwrap().1, "hello-wörld");
        assert_eq!(done.references.len(), 2);
        let document = Value::from(done.document);
        assert_eq!(document["moment"], "2026-12-29T08:00:00Z");
        assert_eq!(document["related"], json!([other]));
        assert_eq!(document["old"], "kept", "retired values are not lost");
        assert_eq!(document["sections"][0]["_key"], "a1");
        assert_eq!(
            document["sections"][1]["_key"].as_str().unwrap().len(),
            12,
            "a missing key is made"
        );
        let again = run(document.clone(), true, Purpose::Save).ok().unwrap();
        assert_eq!(Value::from(again.document), document);
    }

    #[test]
    fn every_problem_names_its_place() {
        let given = json!({
            "headline": "longer than ten", "address": "Not A Slug", "price": 1.5, "day": "2026-02-30", "moment": "now",
            "related": ["x"], "color": "red",
            "sections": [{ "_type": "quote", "_key": "a1", "emphasis": "loud" }],
        });
        let mut problems = run(given, true, Purpose::Save).err().unwrap();
        problems.sort();
        let expected = [
            ("address", "invalid_slug"),
            ("color", "unknown_field"),
            ("day", "invalid_date"),
            ("headline", "too_long"),
            ("moment", "invalid_date"),
            ("price", "not_whole"),
            ("related", "unknown_entry"),
            ("sections/a1/emphasis", "unknown_option"),
        ];
        assert_eq!(
            problems,
            expected.map(|(path, problem)| (path.to_owned(), problem))
        );
    }

    #[test]
    fn only_publishing_needs_everything() {
        let given = json!({ "headline": " ", "sections": [{ "_type": "quote", "_key": "a1" }] });
        assert!(run(given.clone(), true, Purpose::Save).is_ok());
        let problems = run(given, true, Purpose::Publish).err().unwrap();
        assert_eq!(
            problems,
            [
                ("headline".to_owned(), "required"),
                ("sections/a1/quote".to_owned(), "required")
            ]
        );
    }

    #[test]
    fn other_languages_hold_only_their_own_values() {
        assert!(run(json!({ "headline": "Hallo" }), false, Purpose::Publish).is_ok());
        let problems = run(json!({ "price": 3 }), false, Purpose::Save)
            .err()
            .unwrap();
        assert_eq!(problems, [("price".to_owned(), "main_language_only")]);
    }

    #[test]
    fn strange_lists_are_refused() {
        for (sections, problem) in [
            (json!([{ "_type": "article" }]), "unknown_type"),
            (json!([{ "_key": "a" }, { "_key": "a" }]), "same_key"),
            (json!([{ "_key": "a/b" }]), "invalid_key"),
            (json!([1]), "wrong_kind"),
            (json!({}), "wrong_kind"),
            (Value::from(vec![json!({}); 201]), "too_many"),
        ] {
            let problems = run(json!({ "sections": sections }), true, Purpose::Save)
                .err()
                .unwrap();
            assert_eq!(problems, [("sections".to_owned(), problem)]);
        }
        let problems = run(json!({ "headline": "a\u{0}b" }), true, Purpose::Save)
            .err()
            .unwrap();
        assert_eq!(problems, [("headline".to_owned(), "invalid_characters")]);
    }
}
