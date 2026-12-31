//! What is different between two environments. Only what websites can notice counts: names, help texts and the order do not.

use std::collections::BTreeSet;

use super::{
    dto::{
        ChangedField, Difference, Differences, EntryDifference, FieldChange, MOST_ENTRIES, Side,
        TypeDifference,
    },
    store,
};
use crate::{
    error::Error,
    modules::{
        content::{
            dto::{ContentType, Field},
            settings::Condition,
            shape::{Schema, Shape},
            types,
        },
        projects::access::ProjectDb,
    },
};

/// Without the words that only editors read, such as the names of options.
fn noticed(field: &Field) -> (Shape, [bool; 3], Option<&Condition>) {
    let mut shape = field.shape.clone();
    match &mut shape {
        Shape::Choice { options, .. } => options.iter_mut().for_each(|one| one.name.clear()),
        Shape::Text {
            pattern: Some(pattern),
            ..
        } => pattern.help.clear(),
        _ => {}
    }
    let settings = &field.settings;
    // Each environment prepares its own values, so a filter and a rule take a release as well.
    let marks = [settings.private, settings.filter, settings.unique];
    (shape, marks, settings.visible_when.as_ref())
}

/// A field can have another key and other rules at once.
fn change(new: Option<&Field>, old: Option<&Field>) -> Vec<FieldChange> {
    let (new_active, old_active) = (
        new.is_some_and(Field::active),
        old.is_some_and(Field::active),
    );
    match (new, old) {
        (Some(new), Some(old)) if new_active && old_active => {
            let same = noticed(new) == noticed(old)
                && (&new.slot, &new.earlier) == (&old.slot, &old.earlier)
                && new.required == old.required
                && new.localized == old.localized;
            let mut changes = Vec::new();
            if new.key != old.key {
                changes.push(FieldChange::Renamed);
            }
            if !old.shape.may_become(&new.shape) {
                changes.push(FieldChange::KindChanged);
            } else if !same {
                changes.push(FieldChange::Changed);
            }
            changes
        }
        (_, Some(_)) if new_active => vec![FieldChange::Restored],
        (_, None) if new_active => vec![FieldChange::New],
        (Some(_), _) if old_active => vec![FieldChange::Retired],
        (None, _) if old_active => vec![FieldChange::Gone],
        _ => Vec::new(),
    }
}

/// `None` when websites would notice nothing.
pub fn difference(new: &ContentType, old: Option<&ContentType>) -> Option<TypeDifference> {
    // A type that was deleted and made again has the same key, and none of the old entries.
    let old = old.filter(|old| old.id == new.id);
    fn find<'a>(of: &'a ContentType, field: &Field) -> Option<&'a Field> {
        of.fields.iter().find(|other| other.id == field.id)
    }
    let mut changes = Vec::new();
    if let Some(old) = old {
        let gone = old.fields.iter().filter(|field| find(new, field).is_none());
        for field in new.fields.iter().chain(gone) {
            let before = find(old, field);
            for change in change(find(new, field), before) {
                let renamed = before.filter(|_| change == FieldChange::Renamed);
                changes.push(ChangedField {
                    name: field.name.clone(),
                    change,
                    required: field.required,
                    filled_in: None,
                    old_key: renamed.map(|before| before.key.clone()),
                    new_key: renamed.map(|_| field.key.clone()),
                    slots: (before.unwrap_or(field).slots())
                        .map(str::to_owned)
                        .collect(),
                });
            }
        }
        if changes.is_empty() {
            return None;
        }
    }
    Some(TypeDifference {
        id: new.id,
        key: new.key.clone(),
        name: new.name.clone(),
        kind: new.kind,
        state: if old.is_some() {
            Difference::Changed
        } else {
            Difference::New
        },
        fields: new.fields.iter().filter(|field| field.active()).count(),
        changes,
    })
}

/// Types that a release could move, by name. One that was deleted meanwhile is none of them.
pub fn types_between(from: &Schema, to: &Schema, newest: &Schema) -> Vec<TypeDifference> {
    let still_there = |of: &&ContentType| newest.by_id(of.id).is_some();
    let mut found: Vec<_> = from
        .0
        .values()
        .filter(still_there)
        .filter_map(|of| difference(of, to.get(&of.key)))
        .collect();
    found.sort_by_cached_key(|of| of.name.to_lowercase());
    found
}

/// The type itself and every component in it.
pub(in crate::modules::content) fn with_components<'a>(
    schema: &'a Schema,
    key: &'a str,
    found: &mut BTreeSet<&'a str>,
) {
    if !found.insert(key) {
        return;
    }
    let fields = schema.get(key).into_iter().flat_map(|of| &of.fields);
    for inner in fields.flat_map(|field| field.shape.components()) {
        with_components(schema, inner, found);
    }
}

pub async fn differences(db: &mut ProjectDb, from: Side, to: Side) -> Result<Differences, Error> {
    let source = types::schema_in(db, from.id, from.kind).await?;
    let target = types::schema_in(db, to.id, to.kind).await?;
    let newest = types::schema(db).await?;
    // Development has no copy that a release could change.
    let found = if to.kind == crate::modules::websites::dto::EnvironmentKind::Development {
        Vec::new()
    } else {
        types_between(&source, &target, &newest)
    };
    let mut rows = store::differences(db, from, to).await?;
    let more = rows.len() > MOST_ENTRIES;
    rows.truncate(MOST_ENTRIES);
    let (same_entries, only_there) = store::others(db, from, to).await?;
    let entries = rows.into_iter().map(|row| {
        let mut used = BTreeSet::new();
        with_components(&source, &row.r#type, &mut used);
        let needs = found.iter().filter(|of| used.contains(of.key.as_str()));
        EntryDifference {
            id: row.id,
            title: row.title,
            state: if row.is_new {
                Difference::New
            } else {
                Difference::Changed
            },
            languages: row.languages.0,
            published_at: row.published_at,
            needs: needs.map(|of| of.key.clone()).collect(),
            r#type: row.r#type,
        }
    });
    Ok(Differences {
        entries: entries.collect(),
        same_types: source.0.len() - found.len().min(source.0.len()),
        types: found,
        more,
        same_entries,
        only_there,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::content::{
        dto::TypeKind,
        shape::{
            Choice,
            tests::{self, *},
        },
    };

    fn article(fields: Vec<Field>) -> ContentType {
        let mut schema = schema(vec![("article", TypeKind::Collection, fields)]);
        schema.0.remove("article").unwrap()
    }

    #[test]
    fn only_what_websites_notice_is_a_difference() {
        let text = || field("title", tests::text());
        let choice = |name: &str, key: &str| {
            let option = Choice {
                key: key.to_owned(),
                name: name.to_owned(),
            };
            let shape = Shape::Choice {
                options: vec![option],
                many: false,
                fewest: None,
                most: None,
            };
            field("look", shape)
        };
        let old = article(vec![text(), choice("Strong", "strong")]);
        let with = |change: &dyn Fn(&mut ContentType)| {
            let mut new = old.clone();
            change(&mut new);
            let found = difference(&new, Some(&old));
            found.map(|found| {
                let changes = found.changes.into_iter();
                changes.map(|field| field.change).collect::<Vec<_>>()
            })
        };
        assert_eq!(with(&|_| ()), None);
        let words = |new: &mut ContentType| {
            new.name = "Post".to_owned();
            new.description = "Longer".to_owned();
            new.needs_review = true;
            new.fields[0].name = "Headline".to_owned();
            new.fields[0].help = "Short".to_owned();
            new.fields[1] = Field {
                id: new.fields[1].id,
                ..choice("Bold", "strong")
            };
            new.fields.reverse();
        };
        assert_eq!(with(&words), None);
        assert_eq!(
            with(&|new| new.fields[1].shape = choice("Strong", "bold").shape),
            Some(vec![FieldChange::Changed])
        );
        assert_eq!(
            with(&|new| new.fields[0].settings.filter = true),
            Some(vec![FieldChange::Changed])
        );
        assert_eq!(
            with(&|new| new.fields[0].settings.unique = true),
            Some(vec![FieldChange::Changed])
        );
        assert_eq!(
            with(&|new| new.fields[0].key = "headline".to_owned()),
            Some(vec![FieldChange::Renamed])
        );
        assert_eq!(
            with(&|new| {
                new.fields[0].key = "headline".to_owned();
                new.fields[0].required = true;
            }),
            Some(vec![FieldChange::Renamed, FieldChange::Changed])
        );
        assert_eq!(
            with(&|new| new.fields[0].shape = Shape::Date {}),
            Some(vec![FieldChange::KindChanged])
        );
        assert_eq!(
            with(&|new| new.fields[0].required = true),
            Some(vec![FieldChange::Changed])
        );
        assert_eq!(
            with(&|new| new.fields[0].settings.private = true),
            Some(vec![FieldChange::Changed])
        );
        assert_eq!(
            with(&|new| new.fields[0].settings.unit = Some("kg".to_owned())),
            None
        );
        let now = time::OffsetDateTime::now_utc();
        assert_eq!(
            with(&|new| new.fields[0].retired_at = Some(now)),
            Some(vec![FieldChange::Retired])
        );
        assert_eq!(
            with(&|new| {
                new.fields[0] = field("summary", tests::text());
            }),
            Some(vec![FieldChange::New, FieldChange::Gone])
        );
        let mut retired = field("note", tests::text());
        retired.retired_at = Some(now);
        assert_eq!(with(&|new| new.fields.push(retired.clone())), None);
        assert_eq!(
            change(Some(&text()), Some(&retired)),
            [FieldChange::Restored]
        );
        assert_eq!(difference(&old, None).unwrap().state, Difference::New);
        assert_eq!(
            difference(&article(vec![text()]), Some(&old))
                .unwrap()
                .state,
            Difference::New,
            "made again"
        );
    }
}
