//! The one list of field kinds. The Studio and scripts read it instead of keeping their own.

use serde::Serialize;
use utoipa::ToSchema;

use super::{
    convert::{self, Conversion},
    rich_text::{BlockKind, TextForm, TextRules},
    shape::Shape,
};
use crate::modules::media::dto::MediaKind;

/// A setting that only some kinds take. Section, width, condition and private are for all but the address.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Setting {
    Default,
    Placeholder,
    Unit,
    Section,
    Width,
    VisibleWhen,
    Private,
    Filter,
    Unique,
}

#[derive(Serialize, ToSchema)]
pub struct FieldKind {
    #[schema(example = "text")]
    pub kind: &'static str,
    #[schema(example = "Text")]
    pub name: &'static str,
    pub explanation: &'static str,
    /// Kinds with the same one belong together.
    #[schema(example = "Text")]
    pub group: &'static str,
    /// What a new field starts with. A choice, a reference and a component still need theirs filled in.
    pub start: Shape,
    /// The rules of its shape that can be set.
    #[schema(value_type = Vec<String>, example = json!(["shortest", "longest", "pattern"]))]
    pub rules: &'static [&'static str],
    pub settings: Vec<Setting>,
    /// What a field of this kind can become later. Everything else needs a new field.
    pub conversions: Vec<Conversion>,
}

#[derive(Serialize, ToSchema)]
pub struct FieldKinds {
    pub kinds: Vec<FieldKind>,
}

impl Shape {
    pub fn settings(&self) -> Vec<Setting> {
        use Setting::{
            Default, Filter, Placeholder, Private, Section, Unique, Unit, VisibleWhen, Width,
        };
        let mut all = vec![Section, Width];
        if !matches!(self, Self::Slug {}) {
            all.extend([VisibleWhen, Private]);
        }
        if self.can_start_with_a_value() {
            all.push(Default);
        }
        if matches!(
            self,
            Self::Text { .. }
                | Self::LongText { .. }
                | Self::Slug {}
                | Self::Email {}
                | Self::Link {}
                | Self::Number { .. }
                | Self::Decimal { .. }
        ) {
            all.push(Placeholder);
        }
        if matches!(self, Self::Number { .. } | Self::Decimal { .. }) {
            all.push(Unit);
        }
        if !matches!(
            self,
            Self::LongText { .. }
                | Self::RichText(_)
                | Self::Json {}
                | Self::Component { .. }
                | Self::Blocks { .. }
        ) {
            all.push(Filter);
        }
        // An address is always the only one.
        if matches!(
            self,
            Self::Text { .. } | Self::Email {} | Self::Number { .. } | Self::Decimal { .. }
        ) {
            all.push(Unique);
        }
        all
    }
}

const TEXT: &str = "Text";
const NUMBERS: &str = "Numbers and dates";
const CHOICES: &str = "Choices and files";
const OTHERS: &str = "Other entries and groups";

pub fn all() -> FieldKinds {
    let kind = |group, kind, name, explanation, rules, start: Shape| FieldKind {
        kind,
        name,
        explanation,
        group,
        rules,
        settings: start.settings(),
        conversions: convert::conversions(kind),
        start,
    };
    let kinds = vec![
        kind(
            TEXT,
            "text",
            "Text",
            "One line. The first text field names the entry.",
            &["shortest", "longest", "pattern"],
            Shape::Text {
                shortest: None,
                longest: None,
                pattern: None,
            },
        ),
        kind(
            TEXT,
            "long_text",
            "Long text",
            "Several lines without formatting.",
            &["shortest", "longest"],
            Shape::LongText {
                shortest: None,
                longest: None,
            },
        ),
        kind(
            TEXT,
            "rich_text",
            "Rich text",
            "Headings, lists, pictures, tables and formatted text.",
            &["blocks", "largest_heading", "longest", "form"],
            Shape::RichText(TextRules {
                blocks: Some(vec![
                    BlockKind::Header,
                    BlockKind::List,
                    BlockKind::Checklist,
                    BlockKind::Quote,
                    BlockKind::Image,
                    BlockKind::Table,
                    BlockKind::Code,
                    BlockKind::Delimiter,
                ]),
                largest_heading: None,
                longest: None,
                form: Some(TextForm::Blocks),
            }),
        ),
        kind(
            TEXT,
            "slug",
            "Address",
            "The last part of a page address. No two entries of a type share one.",
            &[],
            Shape::Slug {},
        ),
        kind(
            TEXT,
            "email",
            "Email",
            "One email address. Rushwork never writes to it.",
            &[],
            Shape::Email {},
        ),
        kind(
            TEXT,
            "link",
            "Link",
            "A web address, an email address, a phone number or a path on your website.",
            &[],
            Shape::Link {},
        ),
        kind(
            NUMBERS,
            "number",
            "Number",
            "A count, a size or an order.",
            &["whole", "least", "most"],
            Shape::Number {
                whole: false,
                least: None,
                most: None,
            },
        ),
        kind(
            NUMBERS,
            "decimal",
            "Decimal",
            "A price or a measure that keeps every digit.",
            &["places", "least", "most"],
            Shape::Decimal {
                places: 2,
                least: None,
                most: None,
            },
        ),
        kind(
            NUMBERS,
            "date",
            "Date",
            "A day without a time.",
            &[],
            Shape::Date {},
        ),
        kind(
            NUMBERS,
            "date_time",
            "Date and time",
            "A moment, stored in UTC.",
            &[],
            Shape::DateTime {},
        ),
        kind(
            CHOICES,
            "yes_no",
            "Yes or no",
            "One box to tick.",
            &[],
            Shape::YesNo {},
        ),
        kind(
            CHOICES,
            "choice",
            "Choice",
            "One or more of a fixed list.",
            &["options", "many", "fewest", "most"],
            Shape::Choice {
                options: Vec::new(),
                many: false,
                fewest: None,
                most: None,
            },
        ),
        kind(
            CHOICES,
            "media",
            "Media",
            "Pictures, videos, sound or documents from the media library.",
            &["kinds", "many", "fewest", "most"],
            Shape::Media {
                kinds: vec![MediaKind::Image],
                many: false,
                fewest: None,
                most: None,
            },
        ),
        kind(
            OTHERS,
            "reference",
            "Reference",
            "Other entries, such as the author of an article.",
            &["types", "many", "fewest", "most", "once"],
            Shape::Reference {
                types: Vec::new(),
                once: false,
                many: false,
                fewest: None,
                most: None,
            },
        ),
        kind(
            OTHERS,
            "component",
            "Component",
            "A group of fields that several types share.",
            &["component", "many", "fewest", "most"],
            Shape::Component {
                component: String::new(),
                many: false,
                fewest: None,
                most: None,
            },
        ),
        kind(
            OTHERS,
            "blocks",
            "Blocks",
            "Components of different kinds, in the order the editor chooses.",
            &["components", "fewest", "most"],
            Shape::Blocks {
                components: Vec::new(),
                fewest: None,
                most: None,
            },
        ),
        kind(
            OTHERS,
            "json",
            "JSON",
            "Data for the programs of your website, at most 20 KB.",
            &[],
            Shape::Json {},
        ),
    ];
    FieldKinds { kinds }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn each_kind_starts_as_itself() {
        let kinds = all().kinds;
        for kind in &kinds {
            let start = serde_json::to_value(&kind.start).unwrap();
            assert_eq!(start["kind"], kind.kind);
            assert_eq!(kind.start.word().0, kind.kind);
            assert!(serde_json::from_value::<Shape>(start).unwrap() == kind.start);
        }
        let names: BTreeSet<_> = kinds.iter().map(|kind| kind.kind).collect();
        // Adding a kind without naming it here would leave it out of the library.
        assert_eq!(names.len(), 17);
    }
}
