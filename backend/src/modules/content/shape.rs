//! What a field holds. A choice of meaning, never of looks.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    decimal,
    dto::{ContentType, Field, TypeKind},
    pattern::Pattern,
    rich_text::TextRules,
};
use crate::modules::{media::dto::MediaKind, projects::ids::TypeId};

/// Components can sit inside components, up to here.
const DEEPEST: usize = 5;
const MOST_OPTIONS: usize = 100;
pub const LONGEST_TEXT: u32 = 1000;
pub const LONGEST_LONG_TEXT: u32 = 50_000;
pub const MOST_IN_A_LIST: u32 = 200;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// What websites get. It cannot be changed later.
    #[schema(example = "strong")]
    pub key: String,
    #[schema(example = "Strong")]
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Shape {
    /// One line. The first one of a type names its entries.
    Text {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shortest: Option<u32>,
        longest: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<Pattern>,
    },
    /// Several lines without formatting.
    LongText {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        shortest: Option<u32>,
        longest: Option<u32>,
    },
    /// Paragraphs, headings, lists, links and emphasis, stored as blocks.
    RichText(TextRules),
    /// The last part of a page address. No two entries of a type share one.
    Slug {},
    /// One email address, in small letters. Nothing is ever sent to it.
    Email {},
    Number {
        #[serde(default)]
        whole: bool,
        least: Option<f64>,
        most: Option<f64>,
    },
    /// A number that keeps every digit, such as a price. It is text in JSON, because JavaScript would round it.
    Decimal {
        /// How many digits come after the point, up to 6.
        #[schema(maximum = 6)]
        places: u8,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[schema(example = "0.00")]
        least: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<String>,
    },
    YesNo {},
    /// A day, such as `2026-12-29`.
    Date {},
    /// A moment, in UTC.
    DateTime {},
    Choice {
        options: Vec<Choice>,
        #[serde(default)]
        many: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fewest: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u32>,
    },
    /// A web address, an email address, a phone number or a path on the website itself.
    Link {},
    /// Other entries, by their ID.
    Reference {
        types: Vec<String>,
        /// Two entries cannot choose the same one. Drafts and deleted entries count.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        once: bool,
        #[serde(default)]
        many: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fewest: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u32>,
    },
    /// Files, by their ID.
    Media {
        kinds: Vec<MediaKind>,
        #[serde(default)]
        many: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fewest: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u32>,
    },
    /// One kind of component.
    Component {
        component: String,
        #[serde(default)]
        many: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fewest: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u32>,
    },
    /// A list of components of different kinds, in the order the editor chooses.
    Blocks {
        components: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fewest: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        most: Option<u32>,
    },
    /// Data for programs, at most 20 KB. Rushwork never runs it and never shows it as HTML.
    Json {},
}

/// Names that every object in JavaScript has already (ASVS 15.3.6).
const REFUSED_KEYS: [&str; 2] = ["constructor", "prototype"];

/// For a new type. The Studio has a page of its own at `types/new`.
pub fn type_key(text: &str) -> Result<String, &'static str> {
    key(text).and_then(|key| {
        if key == "new" {
            Err("invalid_key")
        } else {
            Ok(key)
        }
    })
}

pub fn key(text: &str) -> Result<String, &'static str> {
    let text = text.trim();
    let mut letters = text.chars();
    if text.is_empty() {
        return Err("required");
    }
    if text.len() > 40 {
        return Err("too_long");
    }
    if letters
        .next()
        .is_some_and(|letter| letter.is_ascii_lowercase())
        && letters
            .all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_')
        && !REFUSED_KEYS.contains(&text)
    {
        Ok(text.to_owned())
    } else {
        Err("invalid_key")
    }
}

/// All types of a project. Every check needs them, because components sit inside each other.
#[derive(Clone, Default)]
pub struct Schema(pub BTreeMap<String, ContentType>);

impl Schema {
    pub fn get(&self, key: &str) -> Option<&ContentType> {
        self.0.get(key)
    }

    pub fn by_id(&self, id: TypeId) -> Option<&ContentType> {
        self.0.values().find(|found| found.id == id)
    }

    fn is(&self, key: &str, component: bool) -> bool {
        self.get(key)
            .is_some_and(|found| (found.kind == TypeKind::Component) == component)
    }

    /// Whether another field, also a retired one, names this type.
    pub fn uses(&self, key: &str) -> bool {
        self.0
            .values()
            .filter(|other| other.key != key)
            .flat_map(|other| &other.fields)
            .any(|field| field.shape.names().contains(&key))
    }

    /// How many levels are below this component. `None` when it contains itself.
    fn depth(&self, key: &str, above: &mut Vec<String>) -> Option<usize> {
        if above.iter().any(|parent| parent == key) {
            return None;
        }
        above.push(key.to_owned());
        let mut deepest = 0;
        for field in self.get(key).iter().flat_map(|found| &found.fields) {
            for inner in field.shape.components() {
                deepest = deepest.max(self.depth(inner, above)? + 1);
            }
        }
        above.pop();
        Some(deepest)
    }

    /// For the moment after a field was added or changed.
    pub fn nests_well(&self) -> Result<(), &'static str> {
        for key in self.0.keys() {
            match self.depth(key, &mut Vec::new()) {
                None => return Err("contains_itself"),
                Some(depth) if depth > DEEPEST => return Err("too_deep"),
                Some(_) => {}
            }
        }
        Ok(())
    }
}

impl Shape {
    /// Whether no two entries may choose the same one.
    pub fn once(&self) -> bool {
        matches!(self, Self::Reference { once: true, .. })
    }

    pub fn components(&self) -> Vec<&str> {
        match self {
            Self::Component { component, .. } => vec![component],
            Self::Blocks { components, .. } => components.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }

    pub fn names(&self) -> Vec<&str> {
        match self {
            Self::Reference { types, .. } => types.iter().map(String::as_str).collect(),
            _ => self.components(),
        }
    }

    /// How many values the field takes, where it takes several.
    pub fn counts(&self) -> (Option<u32>, Option<u32>) {
        match self {
            Self::Choice { fewest, most, .. }
            | Self::Reference { fewest, most, .. }
            | Self::Media { fewest, most, .. }
            | Self::Component { fewest, most, .. }
            | Self::Blocks { fewest, most, .. } => (*fewest, *most),
            _ => (None, None),
        }
    }

    fn many(&self) -> bool {
        match self {
            Self::Choice { many, .. }
            | Self::Reference { many, .. }
            | Self::Media { many, .. }
            | Self::Component { many, .. } => *many,
            Self::Blocks { .. } => true,
            _ => false,
        }
    }

    /// Entries, files and components are chosen for one entry, and an address belongs to one.
    pub fn can_start_with_a_value(&self) -> bool {
        !matches!(
            self,
            Self::Slug {}
                | Self::Reference { .. }
                | Self::Media { .. }
                | Self::Component { .. }
                | Self::Blocks { .. }
        )
    }

    pub fn check(&self, schema: &Schema) -> Result<(), &'static str> {
        let different = |words: Vec<&str>| {
            let count = words.len();
            words.into_iter().collect::<BTreeSet<_>>().len() == count
        };
        let between = |least: Option<u32>, most: Option<u32>, limit: u32| {
            let most = most.unwrap_or(limit);
            let fits = (1..=limit).contains(&most) && (1..=most).contains(&least.unwrap_or(1));
            fits.then_some(()).ok_or("invalid_limit")
        };
        let (fewest, most) = self.counts();
        if !self.many() && (fewest.is_some() || most.is_some()) {
            return Err("invalid_limit");
        }
        between(fewest, most, MOST_IN_A_LIST)?;
        match self {
            Self::Text {
                shortest,
                longest,
                pattern,
            } => {
                between(*shortest, *longest, LONGEST_TEXT)?;
                pattern.as_ref().map_or(Ok(()), Pattern::check)
            }
            Self::LongText { shortest, longest } => between(*shortest, *longest, LONGEST_LONG_TEXT),
            Self::RichText(rules) => rules.check(),
            Self::Number {
                least: Some(least),
                most: Some(most),
                ..
            } if least > most => Err("invalid_limit"),
            Self::Decimal {
                places,
                least,
                most,
            } => {
                let end = |end: &Option<String>, none: i64| match end {
                    Some(end) => decimal::parse(end, *places).map_err(|_| "invalid_limit"),
                    None => Ok(none),
                };
                let fits = *places <= decimal::MOST_PLACES
                    && end(least, i64::MIN)? <= end(most, i64::MAX)?;
                fits.then_some(()).ok_or("invalid_limit")
            }
            Self::Choice { options, .. } => {
                if options.is_empty() {
                    return Err("options_required");
                }
                if options.len() > MOST_OPTIONS {
                    return Err("too_many");
                }
                for option in options {
                    key(&option.key).map_err(|_| "invalid_option")?;
                    crate::modules::auth::domain::fields::name(&option.name)
                        .map_err(|_| "invalid_option")?;
                }
                different(options.iter().map(|option| option.key.as_str()).collect())
                    .then_some(())
                    .ok_or("same_option")
            }
            Self::Reference { types, .. } => {
                if types.is_empty() {
                    return Err("types_required");
                }
                let known = types.iter().all(|name| schema.is(name, false));
                (known && different(self.names()))
                    .then_some(())
                    .ok_or("unknown_type")
            }
            Self::Media { kinds, .. } => {
                if kinds.is_empty() {
                    return Err("kinds_required");
                }
                let count = kinds.iter().collect::<BTreeSet<_>>().len();
                (count == kinds.len()).then_some(()).ok_or("unknown_type")
            }
            Self::Component { .. } | Self::Blocks { .. } => {
                let names = self.components();
                if names.is_empty() {
                    return Err("types_required");
                }
                let known = names.iter().all(|name| schema.is(name, true));
                (known && different(names))
                    .then_some(())
                    .ok_or("unknown_type")
            }
            _ => Ok(()),
        }
    }

    /// The word for its kind in JSON, and whether it takes several values where there is a choice.
    pub fn word(&self) -> (&'static str, Option<bool>) {
        match self {
            Self::Text { .. } => ("text", None),
            Self::LongText { .. } => ("long_text", None),
            Self::RichText(_) => ("rich_text", None),
            Self::Slug {} => ("slug", None),
            Self::Email {} => ("email", None),
            Self::Number { .. } => ("number", None),
            Self::Decimal { .. } => ("decimal", None),
            Self::YesNo {} => ("yes_no", None),
            Self::Date {} => ("date", None),
            Self::DateTime {} => ("date_time", None),
            Self::Choice { many, .. } => ("choice", Some(*many)),
            Self::Link {} => ("link", None),
            Self::Reference { many, .. } => ("reference", Some(*many)),
            Self::Media { many, .. } => ("media", Some(*many)),
            Self::Component { many, .. } => ("component", Some(*many)),
            Self::Blocks { .. } => ("blocks", None),
            Self::Json {} => ("json", None),
        }
    }

    /// Whether values of this kind are read as they are. Every other change needs `convert`.
    pub fn may_become(&self, new: &Self) -> bool {
        match (self, new) {
            (Self::Choice { many, .. }, Self::Choice { many: now, .. })
            | (Self::Reference { many, .. }, Self::Reference { many: now, .. })
            | (Self::Media { many, .. }, Self::Media { many: now, .. }) => many == now,
            (
                Self::Component {
                    component, many, ..
                },
                Self::Component {
                    component: other,
                    many: now,
                    ..
                },
            ) => component == other && many == now,
            _ => std::mem::discriminant(self) == std::mem::discriminant(new),
        }
    }
}

impl Field {
    pub fn active(&self) -> bool {
        self.retired_at.is_none()
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::modules::{content::settings::Settings, projects::ids::FieldId};

    pub fn field(key: &str, shape: Shape) -> Field {
        Field {
            id: FieldId::new(),
            key: key.to_owned(),
            slot: key.to_owned(),
            earlier: Vec::new(),
            name: key.to_owned(),
            help: String::new(),
            shape,
            required: false,
            localized: false,
            settings: Settings::default(),
            retired_at: None,
        }
    }

    pub fn text() -> Shape {
        Shape::Text {
            shortest: None,
            longest: None,
            pattern: None,
        }
    }

    pub fn choice(keys: &[&str], many: bool) -> Shape {
        let options = keys.iter().map(|key| Choice {
            key: (*key).to_owned(),
            name: (*key).to_owned(),
        });
        Shape::Choice {
            options: options.collect(),
            many,
            fewest: None,
            most: None,
        }
    }

    pub fn schema(types: Vec<(&str, TypeKind, Vec<Field>)>) -> Schema {
        Schema(
            types
                .into_iter()
                .map(|(key, kind, fields)| {
                    let found = ContentType {
                        id: TypeId::new(),
                        kind,
                        key: key.to_owned(),
                        name: key.to_owned(),
                        plural: None,
                        description: String::new(),
                        preview_path: None,
                        needs_review: false,
                        fields,
                        entries: 0,
                        version: 1,
                        changed_at: None,
                        archived_at: None,
                    };
                    (key.to_owned(), found)
                })
                .collect(),
        )
    }

    fn of(component: &str) -> Shape {
        Shape::Component {
            component: component.to_owned(),
            many: false,
            fewest: None,
            most: None,
        }
    }

    #[test]
    fn components_never_contain_themselves() {
        let one = |fields| ("a", TypeKind::Component, fields);
        assert!(
            schema(vec![
                one(vec![field("x", of("b"))]),
                ("b", TypeKind::Component, vec![])
            ])
            .nests_well()
            .is_ok()
        );
        assert_eq!(
            schema(vec![one(vec![field("x", of("a"))])]).nests_well(),
            Err("contains_itself")
        );
        let round = schema(vec![
            one(vec![field("x", of("b"))]),
            ("b", TypeKind::Component, vec![field("y", of("a"))]),
        ]);
        assert_eq!(round.nests_well(), Err("contains_itself"));
        let keys = ["a", "b", "c", "d", "e", "f", "g"];
        let chain = keys
            .windows(2)
            .map(|pair| (pair[0], TypeKind::Component, vec![field("x", of(pair[1]))]));
        let mut chain: Vec<_> = chain.collect();
        chain.push(("g", TypeKind::Component, vec![]));
        assert_eq!(schema(chain).nests_well(), Err("too_deep"));
    }

    #[test]
    fn a_field_never_becomes_something_else() {
        let shorter = Shape::Text {
            shortest: None,
            longest: Some(5),
            pattern: None,
        };
        assert!(text().may_become(&shorter));
        assert!(!text().may_become(&Shape::RichText(TextRules::default())));
        assert!(!choice(&[], false).may_become(&choice(&[], true)));
        assert!(!of("a").may_become(&of("b")));
    }

    #[test]
    fn keys() {
        assert_eq!(key(" hero_1 ").unwrap(), "hero_1");
        for wrong in [
            "",
            "Hero",
            "1a",
            "_type",
            "a-b",
            "é",
            &"a".repeat(41),
            "__proto__",
            "constructor",
            "prototype",
        ] {
            assert!(key(wrong).is_err(), "{wrong}");
        }
        assert!(key("new").is_ok() && type_key("new").is_err());
    }
}
