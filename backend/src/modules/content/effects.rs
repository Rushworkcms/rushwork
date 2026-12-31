//! What a draft would do to the entries that exist. It reads them, and changes nothing.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use serde::Serialize;
use serde_json::{Map, Value};
use utoipa::ToSchema;
use uuid::Uuid;

use super::{
    changes::{self, Change, FieldNote},
    convert::{self, Held},
    document::{self, Problem, Purpose},
    drafts::{self, Written},
    dto::{ContentType, KeptValue},
    publishing::with_newest_keys,
    reviews,
    shape::Schema,
    stored,
};
use crate::{
    error::Error,
    modules::projects::{
        access::ProjectDb,
        ids::{EntryId, FieldId, TypeId},
    },
};

/// Languages of entries, not entries.
const MOST_READ: usize = 10_000;
const CHUNK: i64 = 50;
/// A request may take 15 seconds.
const LONGEST: Duration = Duration::from_secs(8);
const MOST_MISFITS: usize = 20;

#[derive(Default, Serialize, ToSchema)]
pub struct Effects {
    /// Each type that has entries with this one, itself or in a component.
    pub types: Vec<TypeEffect>,
    /// Up to 20 values that would no longer fit.
    pub misfits: Vec<Misfit>,
    /// Entries that were approved and need it again, because a value in them changes its kind.
    pub approvals: i64,
    /// There are more entries than the server read. The counts are of those it read.
    pub more: bool,
}

#[derive(Serialize, ToSchema)]
pub struct TypeEffect {
    #[schema(example = "article")]
    pub key: String,
    pub name: String,
    /// All its entries, without deleted ones.
    pub entries: i64,
    pub fields: Vec<FieldEffect>,
}

/// Counts of entries. One with two languages counts once.
#[derive(Clone, Serialize, ToSchema)]
pub struct FieldEffect {
    pub id: FieldId,
    pub key: String,
    /// The field of the entry that holds the component. Missing when the changed type has entries itself.
    #[schema(example = "blocks")]
    pub within: Option<String>,
    /// Have the component there. For a type of its own, all that were read.
    pub holding: i64,
    /// Have a value here.
    pub filled: i64,
    /// Have a value that no longer fits.
    pub unfit: i64,
    /// Need a value before they can be published again.
    pub missing: i64,
    /// Have a text in another language that nobody would see any more.
    pub hidden: i64,
    /// Have no value, and could get the one that the field starts with. Only for fields that have one.
    pub empty: i64,
}

#[derive(Serialize, ToSchema)]
pub struct Misfit {
    pub entry: EntryId,
    pub title: Option<String>,
    /// The key of its content type.
    pub r#type: String,
    #[schema(example = "en")]
    pub language: String,
    #[schema(example = "price")]
    pub path: String,
    #[schema(example = "too_long")]
    pub problem: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Object>, example = 60)]
    pub expected: Option<Value>,
}

/// Entries come one after the other, so the last one is enough to count each once.
#[derive(Default)]
struct Counter(i64, Option<Uuid>);

impl Counter {
    fn add(&mut self, entry: Uuid) {
        if self.1 != Some(entry) {
            self.0 += 1;
            self.1 = Some(entry);
        }
    }
}

#[derive(Default)]
struct Counts {
    filled: Counter,
    unfit: Counter,
    missing: Counter,
    hidden: Counter,
    empty: Counter,
}

/// One place where a document holds the changed type.
struct Place<'a> {
    /// With `/` at its end, or empty for the document itself.
    path: String,
    within: Option<&'a str>,
    values: &'a Map<String, Value>,
}

/// Finds every part of this type, in the way that `document::check` names them.
fn places<'a>(
    schema: &'a Schema,
    of: &'a ContentType,
    wanted: &str,
    here: Place<'a>,
    found: &mut Vec<Place<'a>>,
) {
    let (path, within, values) = (here.path.clone(), here.within, here.values);
    if of.key == wanted {
        found.push(here);
    }
    for field in &of.fields {
        let allowed = field.shape.components();
        let Some(value) = values.get(&field.key).filter(|_| !allowed.is_empty()) else {
            continue;
        };
        let parts = value
            .as_array()
            .map_or_else(|| std::slice::from_ref(value).iter(), |parts| parts.iter());
        for part in parts {
            let of = stored::component(&allowed, part).and_then(|name| schema.get(name));
            let (Some(of), Some(values)) = (of, part.as_object()) else {
                continue;
            };
            let place = part.get("_key").and_then(Value::as_str);
            let place = place.filter(|_| value.is_array());
            let path = match place {
                Some(place) => format!("{path}{}/{place}/", field.key),
                None => format!("{path}{}/", field.key),
            };
            let within = Some(within.unwrap_or(&field.key));
            let part = Place {
                path,
                within,
                values,
            };
            places(schema, of, wanted, part, found);
        }
    }
}

/// The type that has the entries, and its field that holds the component.
type Key = (Uuid, Option<String>);

struct Reading<'a> {
    merged: &'a Schema,
    /// The types of today with the keys of the draft, so that both name a value in the same way.
    today: Schema,
    changed: &'a ContentType,
    holding: BTreeMap<Key, Counter>,
    counts: BTreeMap<(Key, Uuid), Counts>,
    misfits: Vec<Misfit>,
}

impl Reading<'_> {
    fn read(&mut self, one: &Written) -> Result<(), Error> {
        let (merged, today) = (self.merged, &self.today);
        let of = merged.by_id(one.type_id).ok_or(Error::Internal)?;
        let before = today.by_id(one.type_id).ok_or(Error::Internal)?;
        let was = today.by_id(self.changed.id).ok_or(Error::Internal)?;
        let values = one.document.read(merged, of);
        // Read by each of the two, because a value of another kind is not the same value for both.
        let problems = |schema: &Schema, of: &ContentType| -> (Vec<Problem>, Vec<KeptValue>) {
            let values = one.document.read(schema, of);
            let checked = document::check(schema, of, &values, one.main, Purpose::Publish);
            (
                checked.err().unwrap_or_default(),
                one.document.kept(schema, of),
            )
        };
        let (known, lost) = problems(today, before);
        let (mut new, mut kept) = problems(merged, of);
        new.retain(|problem| !known.contains(problem));
        kept.retain(|value| !lost.iter().any(|lost| lost.path == value.path));
        let mut found = Vec::new();
        let whole = Place {
            path: String::new(),
            within: None,
            values: &values,
        };
        places(merged, of, &self.changed.key, whole, &mut found);
        for place in &found {
            let key = (one.type_id.0, place.within.map(str::to_owned));
            self.holding
                .entry(key.clone())
                .or_default()
                .add(one.entry_id);
            for field in &self.changed.fields {
                let counts = self.counts.entry((key.clone(), field.id.0)).or_default();
                let there = place
                    .values
                    .get(&field.key)
                    .is_some_and(|value| !value.is_null());
                let shared = place.within.is_none() && !one.main && !field.localized;
                let had = was.fields.iter().find(|was| was.id == field.id);
                if there && !shared {
                    counts.filled.add(one.entry_id);
                } else if there && had.is_some_and(|had| had.localized) {
                    counts.hidden.add(one.entry_id);
                }
                let nothing = matches!(convert::held(field, one.document.by_slot()), Held::Nothing);
                if place.within.is_none() && !shared && field.settings.default.is_some() && nothing
                {
                    counts.empty.add(one.entry_id);
                }
                let path = format!("{}{}", place.path, field.key);
                let below = format!("{path}/");
                if kept.iter().any(|value| value.path == path) {
                    counts.filled.add(one.entry_id);
                    counts.unfit.add(one.entry_id);
                }
                for problem in &new {
                    if problem.path == path && problem.problem == "required" {
                        counts.missing.add(one.entry_id);
                    } else if problem.path == path || problem.path.starts_with(&below) {
                        counts.unfit.add(one.entry_id);
                    }
                }
            }
        }
        let kept = kept.into_iter().map(|value| Problem {
            path: value.path,
            problem: value.problem,
            expected: value.expected,
        });
        for problem in kept.chain(new) {
            // What is only missing is counted. A list of it would hide the values that somebody has to repair.
            if self.misfits.len() < MOST_MISFITS && problem.problem != "required" {
                self.misfits.push(Misfit {
                    entry: EntryId(one.entry_id),
                    title: one.title.clone(),
                    r#type: of.key.clone(),
                    language: one.language.clone(),
                    path: problem.path,
                    problem: problem.problem,
                    expected: problem.expected,
                });
            }
        }
        Ok(())
    }
}

/// `merged` has the draft in the place of the type. `notes` say what it changes.
pub async fn read(
    db: &mut ProjectDb,
    schema: &Schema,
    merged: &Schema,
    changed: TypeId,
    notes: &[FieldNote],
) -> Result<Effects, Error> {
    let noted: Vec<FieldId> = notes.iter().map(|note| note.id).collect();
    let changed = merged.by_id(changed).ok_or(Error::Internal)?;
    let mut holders = changes::holders(merged, &changed.key);
    holders.retain(|of| of.entries > 0);
    holders.sort_by_cached_key(|of| of.name.to_lowercase());
    let mut reading = Reading {
        merged,
        today: with_newest_keys(schema, merged),
        changed,
        holding: BTreeMap::new(),
        counts: BTreeMap::new(),
        misfits: Vec::new(),
    };
    let types: Vec<Uuid> = holders.iter().map(|of| of.id.0).collect();
    let started = Instant::now();
    let (mut after, mut count, mut more) = (None, 0, false);
    while !types.is_empty() {
        let rows = drafts::written(db, &types, after.as_ref(), CHUNK).await?;
        let Some(last) = rows.last() else { break };
        after = Some((last.entry_id, last.language.clone()));
        count += rows.len();
        for one in &rows {
            reading.read(one)?;
        }
        if rows.len() < usize::try_from(CHUNK).unwrap_or(usize::MAX) {
            break;
        }
        if count >= MOST_READ || started.elapsed() > LONGEST {
            let rest = drafts::written(db, &types, after.as_ref(), 1).await?;
            more = !rest.is_empty();
            break;
        }
    }
    let converted = notes.iter().flat_map(|note| &note.changes);
    let approvals = if converted
        .into_iter()
        .any(|change| *change == Change::KindChanged)
    {
        reviews::approved(db, &types).await?
    } else {
        0
    };
    let types = holders.into_iter().map(|of| TypeEffect {
        key: of.key.clone(),
        name: of.name.clone(),
        entries: of.entries,
        fields: reading.effects(of.id, &noted),
    });
    Ok(Effects {
        types: types.collect(),
        misfits: std::mem::take(&mut reading.misfits),
        approvals,
        more,
    })
}

impl Reading<'_> {
    fn effects(&self, of: TypeId, noted: &[FieldId]) -> Vec<FieldEffect> {
        let here = self.holding.iter().filter(|((id, _), _)| *id == of.0);
        let mut found = Vec::new();
        for (key, holding) in here {
            for field in &self.changed.fields {
                let Some(counts) = self.counts.get(&(key.clone(), field.id.0)) else {
                    continue;
                };
                let touched = counts.unfit.0 + counts.missing.0 + counts.hidden.0 > 0;
                if touched || noted.contains(&field.id) {
                    found.push(FieldEffect {
                        id: field.id,
                        key: field.key.clone(),
                        within: key.1.clone(),
                        holding: holding.0,
                        filled: counts.filled.0,
                        unfit: counts.unfit.0,
                        missing: counts.missing.0,
                        hidden: counts.hidden.0,
                        empty: counts.empty.0,
                    });
                }
            }
        }
        found
    }
}
