//! What websites get of a type, as a JSON Schema (draft 2020-12). Private fields are not in it.

use serde_json::{Map, Value, json};

use super::{
    dto::ContentType,
    pattern::Pattern,
    rich_text::TextForm,
    shape::{LONGEST_LONG_TEXT, LONGEST_TEXT, MOST_IN_A_LIST, Schema, Shape},
};

/// The pattern in the words of JavaScript, if it means the same there.
fn pattern(pattern: &Pattern) -> Option<String> {
    let text = &pattern.matches;
    // `\d` also takes digits of other scripts here, and flags and sets of sets do not exist there.
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        if letter == '\\' && letters.next().is_none_or(char::is_alphanumeric) {
            return None;
        }
    }
    let same = !["(?", "[[", "&&", "--", "~~"]
        .iter()
        .any(|word| text.contains(word));
    same.then(|| format!("^(?:{text})$"))
}

/// Leaves out what is not set.
fn object(parts: impl IntoIterator<Item = (&'static str, Option<Value>)>) -> Value {
    let parts = parts.into_iter();
    let parts = parts.filter_map(|(name, value)| Some((name.to_owned(), value?)));
    Value::Object(parts.collect())
}

fn list(shape: &Shape, many: bool, item: Value) -> Value {
    if !many {
        return item;
    }
    let (fewest, most) = shape.counts();
    object([
        ("type", Some("array".into())),
        ("items", Some(item)),
        ("minItems", fewest.map(Value::from)),
        ("maxItems", Some(most.unwrap_or(MOST_IN_A_LIST).into())),
    ])
}

fn component(key: &str) -> Value {
    json!({ "$ref": format!("#/$defs/component_{key}") })
}

fn value(shape: &Shape) -> Value {
    match shape {
        Shape::Text {
            shortest,
            longest,
            pattern: own,
        } => object([
            ("type", Some("string".into())),
            ("minLength", Some(shortest.unwrap_or(1).into())),
            ("maxLength", Some(longest.unwrap_or(LONGEST_TEXT).into())),
            ("pattern", own.as_ref().and_then(pattern).map(Value::from)),
        ]),
        Shape::LongText { shortest, longest } => json!({
            "type": "string",
            "minLength": shortest.unwrap_or(1),
            "maxLength": longest.unwrap_or(LONGEST_LONG_TEXT),
        }),
        Shape::RichText(rules) => match rules.form() {
            TextForm::Blocks => json!({ "$ref": "#/$defs/text" }),
            TextForm::Html => json!({ "$ref": "#/$defs/text_html" }),
            TextForm::Earlier => json!({
                "type": "object",
                "properties": { "type": { "const": "doc" }, "content": { "type": "array" } },
                "required": ["type", "content"],
            }),
        },
        Shape::Slug {} => json!({
            "type": "string", "maxLength": 100, "pattern": "^[a-z0-9]+(?:-[a-z0-9]+)*$",
        }),
        Shape::Email {} => json!({ "type": "string", "format": "email" }),
        Shape::Number { whole, least, most } => object([
            (
                "type",
                Some(if *whole { "integer" } else { "number" }.into()),
            ),
            ("minimum", least.map(Value::from)),
            ("maximum", most.map(Value::from)),
        ]),
        Shape::Decimal { places, .. } => {
            let part = match places {
                0 => String::new(),
                places => format!(r"\.[0-9]{{{places}}}"),
            };
            json!({ "type": "string", "pattern": format!("^-?(?:0|[1-9][0-9]*){part}$") })
        }
        Shape::YesNo {} => json!({ "type": "boolean" }),
        Shape::Date {} => json!({ "type": "string", "format": "date" }),
        Shape::DateTime {} => json!({ "type": "string", "format": "date-time" }),
        Shape::Choice { options, many, .. } => {
            let keys: Vec<&str> = options.iter().map(|option| option.key.as_str()).collect();
            list(shape, *many, json!({ "enum": keys }))
        }
        Shape::Link {} => json!({ "type": "string", "maxLength": 2048 }),
        // Websites get only what is published, so fewer can arrive than the field asks for.
        Shape::Reference { many, .. } => {
            let one = json!({ "$ref": "#/$defs/entry" });
            if *many {
                json!({ "type": "array", "items": one })
            } else {
                one
            }
        }
        Shape::Media { many, .. } => {
            let one = json!({ "$ref": "#/$defs/file" });
            if *many {
                json!({ "type": "array", "items": one })
            } else {
                one
            }
        }
        Shape::Component {
            component: key,
            many,
            ..
        } => list(shape, *many, component(key)),
        Shape::Blocks { components, .. } => {
            let all: Vec<Value> = components.iter().map(|key| component(key)).collect();
            list(shape, true, json!({ "anyOf": all }))
        }
        Shape::Json {} => json!(true),
    }
}

fn fields(of: &ContentType) -> (Map<String, Value>, Vec<Value>) {
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in of.fields.iter().filter(|field| field.is_public()) {
        let mut one = value(&field.shape);
        if let Some(one) = one.as_object_mut() {
            one.insert("title".to_owned(), field.name.as_str().into());
            if !field.help.is_empty() {
                one.insert("description".to_owned(), field.help.as_str().into());
            }
        }
        properties.insert(field.key.clone(), one);
        // A reference or a file can be gone by the time a website asks.
        let stays = !matches!(field.shape, Shape::Reference { .. } | Shape::Media { .. });
        if field.required && field.settings.visible_when.is_none() && stays {
            required.push(field.key.as_str().into());
        }
    }
    (properties, required)
}

/// The type itself is not in it, only the components that its fields use.
fn components(schema: &Schema, of: &ContentType, defs: &mut Map<String, Value>) {
    for field in of.fields.iter().filter(|field| field.is_public()) {
        for key in field.shape.components() {
            let name = format!("component_{key}");
            let Some(of) = schema.get(key).filter(|_| !defs.contains_key(&name)) else {
                continue;
            };
            let (mut properties, mut required) = fields(of);
            properties.insert("_type".to_owned(), json!({ "const": key }));
            properties.insert("_key".to_owned(), json!({ "type": "string" }));
            required.push("_type".into());
            defs.insert(
                name,
                json!({ "title": of.name, "type": "object", "properties": properties, "required": required }),
            );
            components(schema, of, defs);
        }
    }
}

fn rich_text(pieces: &Value) -> Value {
    let block = |kind: &str, data: Value, required: &[&str]| {
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string" },
                "type": { "const": kind },
                "data": { "type": "object", "properties": data, "required": required },
            },
            "required": ["id", "type", "data"],
        })
    };
    let words = json!({ "type": "string" });
    let blocks = [
        block("paragraph", json!({ "text": pieces }), &["text"]),
        block(
            "header",
            json!({ "text": pieces, "level": { "enum": [2, 3, 4] } }),
            &["text", "level"],
        ),
        block(
            "list",
            json!({
                "style": { "enum": ["unordered", "ordered", "checklist"] },
                "meta": { "type": "object", "properties": { "start": { "type": "integer" } } },
                "items": { "type": "array", "items": { "type": "object" } },
            }),
            &["style", "items"],
        ),
        block(
            "quote",
            json!({ "text": pieces, "caption": pieces }),
            &["text", "caption"],
        ),
        block(
            "image",
            json!({ "file": { "$ref": "#/$defs/file" }, "caption": pieces }),
            &["file", "caption"],
        ),
        block(
            "table",
            json!({
                "withHeadings": { "type": "boolean" },
                "content": { "type": "array", "items": { "type": "array", "items": pieces } },
            }),
            &["withHeadings", "content"],
        ),
        block(
            "code",
            json!({ "code": words, "language": words }),
            &["code"],
        ),
        block("delimiter", json!({}), &[]),
    ];
    json!({
        "type": "object",
        "properties": { "blocks": { "type": "array", "items": { "anyOf": blocks } } },
        "required": ["blocks"],
    })
}

pub fn of_type(schema: &Schema, of: &ContentType) -> Value {
    let mut defs = Map::new();
    components(schema, of, &mut defs);
    let mark = json!({ "type": "boolean" });
    let pieces = json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "text": { "type": "string" }, "bold": mark, "italic": mark, "strike": mark, "code": mark,
                "link": { "type": "string" },
            },
            "required": ["text"],
        },
    });
    defs.insert("text".to_owned(), rich_text(&pieces));
    defs.insert(
        "text_html".to_owned(),
        rich_text(&json!({ "type": "string" })),
    );
    defs.insert(
        "file".to_owned(),
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "format": "uuid" },
                "name": { "type": "string" },
                "url": { "type": ["string", "null"] },
            },
            "required": ["id", "name"],
        }),
    );
    defs.insert(
        "entry".to_owned(),
        json!({
            "type": "object",
            "properties": {
                "id": { "type": "string", "format": "uuid" },
                "type": { "type": "string" },
                "slug": { "type": ["string", "null"] },
            },
            "required": ["id", "type"],
        }),
    );
    let (properties, required) = fields(of);
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": of.name,
        "description": of.description,
        "type": "object",
        "properties": properties,
        "required": required,
        "$defs": defs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::content::{
        document::{self, Purpose},
        dto::TypeKind,
        shape::tests::*,
    };

    fn valid(schema: &Schema, document: &Value) -> bool {
        let of = schema.get("article").unwrap();
        let schema = of_type(schema, of);
        jsonschema::options()
            .should_validate_formats(true)
            .build(&schema)
            .unwrap()
            .is_valid(document)
    }

    #[test]
    fn the_schema_and_the_check_agree() {
        let limited = Shape::Text {
            shortest: Some(2),
            longest: Some(4),
            pattern: Some(Pattern {
                matches: "[a-c]+".to_owned(),
                help: "Letters from a to c.".to_owned(),
            }),
        };
        let number = Shape::Number {
            whole: true,
            least: Some(1.0),
            most: Some(5.0),
        };
        let decimal = Shape::Decimal {
            places: 2,
            least: None,
            most: None,
        };
        let mut two = choice(&["a", "b", "c"], true);
        if let Shape::Choice { fewest, most, .. } = &mut two {
            (*fewest, *most) = (Some(2), Some(2));
        }
        // A value in its fixed form, and whether the field takes it.
        let cases = [
            (limited.clone(), json!("abc"), true),
            (limited.clone(), json!("a"), false),
            (limited.clone(), json!("aaaaa"), false),
            (limited.clone(), json!("abd"), false),
            (limited, json!(5), false),
            (number.clone(), json!(5), true),
            (number.clone(), json!(6), false),
            (number.clone(), json!(1.5), false),
            (number, json!("1"), false),
            (decimal.clone(), json!("-0.05"), true),
            (decimal.clone(), json!("1.234"), false),
            (decimal, json!(1.5), false),
            (two.clone(), json!(["a", "b"]), true),
            (two.clone(), json!(["a"]), false),
            (two.clone(), json!(["a", "b", "c"]), false),
            (two, json!(["a", "d"]), false),
            (choice(&["a"], false), json!("a"), true),
            (choice(&["a"], false), json!("b"), false),
            (Shape::YesNo {}, json!(false), true),
            (Shape::YesNo {}, json!("no"), false),
            (Shape::Date {}, json!("2026-02-28"), true),
            (Shape::Date {}, json!("2026-02-30"), false),
            (Shape::DateTime {}, json!("2026-02-28T10:00:00Z"), true),
            (Shape::DateTime {}, json!("yesterday"), false),
            (Shape::Slug {}, json!("a-b"), true),
            (Shape::Slug {}, json!("a--b"), false),
            (Shape::Email {}, json!("you@example.com"), true),
            (Shape::Email {}, json!("you"), false),
            (Shape::Json {}, json!({ "a": [1, null] }), true),
        ];
        for (shape, value, fine) in cases {
            let mut one = field("value", shape);
            one.required = true;
            let schema = schema(vec![("article", TypeKind::Collection, vec![one])]);
            let of = schema.get("article").unwrap();
            let given = json!({ "value": value });
            let checked = document::check(
                &schema,
                of,
                given.as_object().unwrap(),
                true,
                Purpose::Publish,
            );
            assert_eq!(checked.is_ok(), fine, "check {given}");
            assert_eq!(valid(&schema, &given), fine, "schema {given}");
            if let Ok(checked) = checked {
                assert_eq!(Value::from(checked.document), given, "the fixed form");
            }
        }
    }

    #[test]
    fn required_and_private_fields() {
        let mut name = field("name", text());
        name.required = true;
        let mut note = field("note", text());
        note.required = true;
        note.settings.private = true;
        let schema = schema(vec![("article", TypeKind::Collection, vec![name, note])]);
        assert!(!valid(&schema, &json!({})));
        assert!(valid(&schema, &json!({ "name": "a" })));
        let shown = of_type(&schema, schema.get("article").unwrap()).to_string();
        assert!(!shown.contains("note"), "{shown}");
    }

    #[test]
    fn a_pattern_that_javascript_reads_differently_is_left_out() {
        let of = |matches: &str| {
            pattern(&Pattern {
                matches: matches.to_owned(),
                help: String::new(),
            })
        };
        assert_eq!(of("[A-Z]+-[0-9]{4}").unwrap(), "^(?:[A-Z]+-[0-9]{4})$");
        assert_eq!(of(r"a\.b").unwrap(), r"^(?:a\.b)$");
        for other in [r"\d+", "(?i)a", "[a-z&&b]", r"\p{L}"] {
            assert_eq!(of(other), None, "{other}");
        }
    }
}
