//! What a field holds. A choice of meaning, never of looks.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::dto::{ContentType, Field, TypeKind};
use crate::modules::{media::dto::MediaKind, projects::ids::TypeId};

/// Components can sit inside components, up to here.
const DEEPEST: usize = 5;
const MOST_OPTIONS: usize = 100;
pub const LONGEST_TEXT: u32 = 1000;
pub const LONGEST_LONG_TEXT: u32 = 50_000;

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
        longest: Option<u32>,
    },
    /// Several lines without formatting.
    LongText {
        longest: Option<u32>,
    },
    /// Headings, lists, links and emphasis, stored as JSON.
    RichText {},
    /// The last part of a page address. No two entries of a type share one.
    Slug {},
    Number {
        #[serde(default)]
        whole: bool,
        least: Option<f64>,
        most: Option<f64>,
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
    },
    /// A web address, an email address, a phone number or a path on the website itself.
    Link {},
    /// Other entries, by their ID.
    Reference {
        types: Vec<String>,
        #[serde(default)]
        many: bool,
    },
    /// Files, by their ID.
    Media {
        kinds: Vec<MediaKind>,
        #[serde(default)]
        many: bool,
    },
    /// One kind of component.
    Component {
        component: String,
        #[serde(default)]
        many: bool,
    },
    /// A list of components of different kinds, in the order the editor chooses.
    Blocks {
        components: Vec<String>,
    },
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
    pub fn components(&self) -> Vec<&str> {
        match self {
            Self::Component { component, .. } => vec![component],
            Self::Blocks { components } => components.iter().map(String::as_str).collect(),
            _ => Vec::new(),
        }
    }

    fn names(&self) -> Vec<&str> {
        match self {
            Self::Reference { types, .. } => types.iter().map(String::as_str).collect(),
            _ => self.components(),
        }
    }

    pub fn check(&self, schema: &Schema) -> Result<(), &'static str> {
        let different = |words: Vec<&str>| {
            let count = words.len();
            words.into_iter().collect::<BTreeSet<_>>().len() == count
        };
        match self {
            Self::Text { longest: Some(0) } | Self::LongText { longest: Some(0) } => {
                Err("invalid_limit")
            }
            Self::Text {
                longest: Some(most),
            } if *most > LONGEST_TEXT => Err("invalid_limit"),
            Self::LongText {
                longest: Some(most),
            } if *most > LONGEST_LONG_TEXT => Err("invalid_limit"),
            Self::Number {
                least: Some(least),
                most: Some(most),
                ..
            } if least > most => Err("invalid_limit"),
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

    /// Stored values must stay readable, so a field never becomes something else.
    pub fn may_become(&self, new: &Self) -> bool {
        match (self, new) {
            (Self::Choice { many, .. }, Self::Choice { many: now, .. })
            | (Self::Reference { many, .. }, Self::Reference { many: now, .. })
            | (Self::Media { many, .. }, Self::Media { many: now, .. }) => many == now,
            (
                Self::Component { component, many },
                Self::Component {
                    component: other,
                    many: now,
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
    use crate::modules::projects::ids::FieldId;

    pub fn field(key: &str, shape: Shape) -> Field {
        Field {
            id: FieldId::new(),
            key: key.to_owned(),
            slot: key.to_owned(),
            name: key.to_owned(),
            help: String::new(),
            shape,
            required: false,
            localized: false,
            retired_at: None,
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
                        description: String::new(),
                        preview_path: None,
                        needs_review: false,
                        fields,
                        entries: 0,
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
        let choice = |many| Shape::Choice {
            options: vec![],
            many,
        };
        assert!(Shape::Text { longest: None }.may_become(&Shape::Text { longest: Some(5) }));
        assert!(!Shape::Text { longest: None }.may_become(&Shape::RichText {}));
        assert!(!choice(false).may_become(&choice(true)));
        assert!(!of("a").may_become(&of("b")));
    }

    #[test]
    fn keys() {
        assert_eq!(key(" hero_1 ").unwrap(), "hero_1");
        for wrong in ["", "Hero", "1a", "_type", "a-b", "é", &"a".repeat(41)] {
            assert!(key(wrong).is_err(), "{wrong}");
        }
    }
}
