//! Everything that has to be right before a release may run. Asked for the summary, and again when it runs.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    compare,
    dto::{MOST_ENTRIES, Moving, ReleaseProblem, Side, Work},
    store::{self, Address},
};
use crate::{
    error::Error,
    modules::{
        content::{
            dto::{ContentType, TypeKind},
            publishing::{self, Ready, Types},
            shape::Schema,
            types,
            values::{self, Of, Rule, Taken},
        },
        media,
        projects::{
            access::ProjectDb,
            ids::{EntryId, TypeId},
        },
        websites::dto::EnvironmentKind,
    },
};

/// So many documents are in memory at once.
pub const CHUNK: usize = 50;
const MOST_PROBLEMS: usize = 200;

/// Turns what somebody chose into exact types and versions. Also returns what is not there any more.
pub async fn collect(
    db: &mut ProjectDb,
    from: Side,
    to: Side,
    chosen: &[TypeId],
    entries: &[EntryId],
) -> Result<(Work, Vec<ReleaseProblem>), Error> {
    if chosen.is_empty() && entries.is_empty() {
        return Err(Error::InvalidFields(vec![("entries", "required")]));
    }
    if entries.len() > MOST_ENTRIES {
        return Err(Error::InvalidFields(vec![("entries", "too_many")]));
    }
    if to.kind == EnvironmentKind::Development && !chosen.is_empty() {
        return Err(Error::InvalidFields(vec![("types", "always_newest")]));
    }
    let source = types::schema_in(db, from.id, from.kind).await?;
    let newest = types::schema(db).await?;
    let wanted: BTreeSet<Uuid> = chosen.iter().map(|id| id.0).collect();
    let mut found = Vec::new();
    for id in wanted {
        let of = source
            .by_id(TypeId(id))
            .filter(|of| newest.by_id(of.id).is_some())
            .ok_or_else(|| Error::InvalidFields(vec![("types", "unknown")]))?;
        // The count of entries changes all the time and belongs to nobody's copy.
        found.push(ContentType {
            entries: 0,
            ..of.clone()
        });
    }
    let moving = store::moving(db, from, to, entries).await?;
    let there: BTreeSet<Uuid> = moving.iter().map(|one| one.entry).collect();
    let wanted: BTreeSet<Uuid> = entries.iter().map(|id| id.0).collect();
    let problems = wanted.difference(&there).map(|id| ReleaseProblem {
        problem: "not_published".to_owned(),
        entry: Some(EntryId(*id)),
        ..ReleaseProblem::default()
    });
    let problems = problems.collect();
    let work = Work {
        from,
        to,
        types: found,
        entries: moving,
    };
    Ok((work, problems))
}

/// Changes as soon as anything in the summary would read differently.
pub fn seen(work: &Work, target: &Schema) -> Result<String, Error> {
    let changes = work.types.iter().map(|of| {
        let before = target.get(&of.key).map(|of| ContentType {
            entries: 0,
            ..of.clone()
        });
        (of, before)
    });
    let all = (
        work.from.id,
        work.to.id,
        changes.collect::<Vec<_>>(),
        &work.entries,
    );
    fingerprint(&all)
}

/// The same for the same content, and different as soon as anything in it is.
pub(in crate::modules::content) fn fingerprint(
    of: &impl serde::Serialize,
) -> Result<String, Error> {
    let all = serde_json::to_vec(of).map_err(|_| Error::Internal)?;
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(all) {
        text.push_str(&format!("{byte:02x}"));
    }
    Ok(text)
}

/// The types that the target has after the release.
fn after(source: &Schema, target: Schema, chosen: &[ContentType]) -> (Schema, Vec<ReleaseProblem>) {
    let mut merged = target;
    for of in chosen {
        merged.0.insert(of.key.clone(), of.clone());
    }
    let mut problems = Vec::new();
    for of in chosen {
        let used: BTreeSet<&str> = of
            .fields
            .iter()
            .flat_map(|field| field.shape.components())
            .collect();
        for key in used {
            let there = merged.get(key);
            if there.is_none_or(|of| of.kind != TypeKind::Component) {
                problems.push(ReleaseProblem {
                    problem: "component_missing".to_owned(),
                    r#type: Some(of.key.clone()),
                    other_type: Some(key.to_owned()),
                    can_add: source.get(key).is_some(),
                    ..ReleaseProblem::default()
                });
            }
        }
    }
    if merged.nests_well().is_err() {
        problems.push(ReleaseProblem {
            problem: "types_do_not_fit".to_owned(),
            ..ReleaseProblem::default()
        });
    }
    (merged, problems)
}

/// What the check of one document found and the next questions need.
struct Fact {
    address: Option<(String, Address)>,
    /// Values that no two entries may have there.
    alone: Vec<(String, Taken)>,
    links: Vec<(String, Uuid)>,
    files: Vec<(String, Uuid)>,
}

pub struct Checked {
    pub problems: Vec<ReleaseProblem>,
    pub types: Types,
    /// Who approved which version, for types that need a review.
    pub approvals: BTreeMap<(Uuid, String), String>,
    /// The addresses that the release will take.
    pub addresses: Vec<Address>,
    /// Those that its entries show.
    pub files: Vec<Uuid>,
}

pub(super) fn about(one: &Moving, problem: &str) -> ReleaseProblem {
    ReleaseProblem {
        problem: problem.to_owned(),
        entry: Some(EntryId(one.entry)),
        language: Some(one.language.clone()),
        number: Some(one.number),
        ..ReleaseProblem::default()
    }
}

/// Asks everything about everything, so that a person can solve all of it at once.
/// `step` hears how many entries are read. It is asked before any row is locked, because this takes the longest.
pub async fn check(
    db: &mut ProjectDb,
    work: &Work,
    mut step: impl AsyncFnMut(usize) -> Result<(), Error>,
) -> Result<Checked, Error> {
    let source = types::schema_in(db, work.from.id, work.from.kind).await?;
    let newest = types::schema(db).await?;
    let (types, mut problems) = if work.to.kind == EnvironmentKind::Development {
        (Types::same(newest), Vec::new())
    } else {
        let target = types::schema_in(db, work.to.id, work.to.kind).await?;
        let (merged, problems) = after(&source, target, &work.types);
        (Types::after(newest, merged), problems)
    };
    for of in &work.types {
        if types.newest.by_id(of.id).is_none() {
            problems.push(ReleaseProblem {
                problem: "type_gone".to_owned(),
                r#type: Some(of.key.clone()),
                ..ReleaseProblem::default()
            });
        }
    }
    let languages = types::languages(db).await?;
    let main = languages.into_iter().find(|language| language.main);
    let main = main.ok_or(Error::Internal)?.code;

    let alone = values::ready(db, work.to.id, Rule::Unique).await?;
    let mut facts = Vec::with_capacity(work.entries.len());
    let mut without_type = BTreeSet::new();
    let mut read = BTreeSet::new();
    for chunk in work.entries.chunks(CHUNK) {
        let mut documents = store::documents(db, chunk).await?;
        for one in chunk {
            read.insert(one.entry);
            let Some(document) = documents.remove(&(one.entry, one.language.clone())) else {
                problems.push(about(one, "gone"));
                continue;
            };
            let of = TypeId(one.type_id);
            match publishing::fit(&types, of, one.number, document, one.language == main) {
                Ok(ready) => {
                    let held = held(&types, one, &ready, &alone);
                    let checked = ready.checked;
                    let links = checked.references.into_iter();
                    let files = checked.media.into_iter();
                    let fact = Fact {
                        address: checked
                            .slug
                            .map(|(path, slug)| (path, (one.type_id, one.language.clone(), slug))),
                        alone: held,
                        links: links.map(|link| (link.path, link.target)).collect(),
                        files: files.map(|file| (file.path, file.target)).collect(),
                    };
                    facts.push((one, fact));
                }
                Err(Error::InvalidContent(found)) => {
                    problems.extend(found.into_iter().map(|found| ReleaseProblem {
                        path: Some(found.path),
                        ..about(one, found.problem)
                    }));
                }
                Err(Error::Conflict(problem, _)) => {
                    // The same is true for all its languages.
                    if without_type.insert(one.entry) {
                        let of = types.newest.by_id(of).ok_or(Error::Internal)?;
                        problems.push(ReleaseProblem {
                            r#type: Some(of.key.clone()),
                            can_add: source.by_id(of.id).is_some(),
                            ..about(one, problem)
                        });
                    }
                }
                Err(error) => return Err(error),
            }
        }
        step(read.len()).await?;
    }

    let entries: Vec<Uuid> = read.into_iter().collect();
    let deleted = store::hold(db, &entries).await?;
    for id in deleted {
        problems.push(ReleaseProblem {
            problem: "entry_deleted".to_owned(),
            entry: Some(EntryId(id)),
            ..ReleaseProblem::default()
        });
    }
    let approvals = reviews(db, work, &types, &mut problems).await?;
    main_first(db, work, &main, &mut problems).await?;
    links(db, work, &facts, &mut problems).await?;
    let files = files(db, &facts, &mut problems).await?;
    let addresses = addresses(db, work, &facts, &mut problems).await?;
    same_values(db, work, &facts, &mut problems).await?;
    problems.truncate(MOST_PROBLEMS);
    Ok(Checked {
        problems,
        types,
        approvals,
        addresses,
        files,
    })
}

async fn reviews(
    db: &mut ProjectDb,
    work: &Work,
    types: &Types,
    problems: &mut Vec<ReleaseProblem>,
) -> Result<BTreeMap<(Uuid, String), String>, Error> {
    let asking = work.entries.iter().filter(|one| {
        let of = types.newest.by_id(TypeId(one.type_id));
        of.is_some_and(|of| publishing::needs_review(of, work.to.kind))
    });
    let asking: Vec<&Moving> = asking.collect();
    let approvals = store::approvals(db, &asking).await?;
    let without = asking
        .into_iter()
        .filter(|one| !approvals.contains_key(&(one.entry, one.language.clone())));
    problems.extend(without.map(|one| about(one, "review_needed")));
    Ok(approvals)
}

/// The main language holds the values that every language shares.
async fn main_first(
    db: &mut ProjectDb,
    work: &Work,
    main: &str,
    problems: &mut Vec<ReleaseProblem>,
) -> Result<(), Error> {
    let with_main = work.entries.iter().filter(|one| one.language == main);
    let with_main: BTreeSet<Uuid> = with_main.map(|one| one.entry).collect();
    let mut without: Vec<&Moving> = work.entries.iter().collect();
    without.retain(|one| !with_main.contains(&one.entry));
    without.dedup_by_key(|one| one.entry);
    let ids: Vec<Uuid> = without.iter().map(|one| one.entry).collect();
    let shown = store::shown(db, work.to.id, &ids).await?;
    without.retain(|one| !shown.contains(&(one.entry, main.to_owned())));
    problems.extend(
        without
            .into_iter()
            .map(|one| about(one, "main_language_first")),
    );
    Ok(())
}

/// Websites would get a link to nothing.
async fn links(
    db: &mut ProjectDb,
    work: &Work,
    facts: &[(&Moving, Fact)],
    problems: &mut Vec<ReleaseProblem>,
) -> Result<(), Error> {
    let moving: BTreeSet<Uuid> = work.entries.iter().map(|one| one.entry).collect();
    let targets = facts.iter().flat_map(|(_, fact)| &fact.links);
    let targets: BTreeSet<Uuid> = targets
        .map(|(_, target)| *target)
        .filter(|target| !moving.contains(target))
        .collect();
    let targets: Vec<Uuid> = targets.into_iter().collect();
    let shown = store::shown(db, work.to.id, &targets).await?;
    let shown: BTreeSet<Uuid> = shown.into_iter().map(|(entry, _)| entry).collect();
    let can_add = store::published(db, work.from.id, &targets).await?;
    let mut said = BTreeSet::new();
    for (one, fact) in facts {
        for (path, target) in &fact.links {
            // Two languages often link to the same entry.
            if !moving.contains(target)
                && !shown.contains(target)
                && said.insert((one.entry, *target))
            {
                problems.push(ReleaseProblem {
                    path: Some(path.clone()),
                    other: Some(EntryId(*target)),
                    can_add: can_add.contains(target),
                    ..about(one, "link_missing")
                });
            }
        }
    }
    Ok(())
}

async fn files(
    db: &mut ProjectDb,
    facts: &[(&Moving, Fact)],
    problems: &mut Vec<ReleaseProblem>,
) -> Result<Vec<Uuid>, Error> {
    let files = facts.iter().flat_map(|(_, fact)| &fact.files);
    let files: BTreeSet<Uuid> = files.map(|(_, file)| *file).collect();
    let files: Vec<Uuid> = files.into_iter().collect();
    let ready = media::store::kinds_of(db, &files).await?;
    for (one, fact) in facts {
        let missing = fact
            .files
            .iter()
            .filter(|(_, file)| !ready.contains_key(file));
        problems.extend(missing.map(|(path, _)| ReleaseProblem {
            path: Some(path.clone()),
            ..about(one, "file_missing")
        }));
    }
    Ok(files)
}

/// The values of a document in fields where no two entries may have the same.
fn held(
    types: &Types,
    one: &Moving,
    ready: &Ready,
    alone: &BTreeSet<Uuid>,
) -> Vec<(String, Taken)> {
    let Some(of) = types.released().by_id(TypeId(one.type_id)) else {
        return Vec::new();
    };
    let rows = values::rows(of, ready.document.by_slot(), ready.main, Of::Copies);
    let rows = rows.into_iter().filter(|row| alone.contains(&row.field.0));
    rows.filter_map(|row| {
        let field = of.fields.iter().find(|field| field.id == row.field)?;
        let taken = (row.field.0, one.language.clone(), row.found.exact);
        field.settings.unique.then(|| (field.key.clone(), taken))
    })
    .collect()
}

/// Like the addresses: two entries of the release may swap their values.
async fn same_values(
    db: &mut ProjectDb,
    work: &Work,
    facts: &[(&Moving, Fact)],
    problems: &mut Vec<ReleaseProblem>,
) -> Result<(), Error> {
    let moving: BTreeSet<(Uuid, &str)> = work
        .entries
        .iter()
        .map(|one| (one.entry, one.language.as_str()))
        .collect();
    let mut wanted: BTreeMap<&Taken, (&Moving, &str)> = BTreeMap::new();
    let taken = |one: &Moving, path: &str, other: Uuid| ReleaseProblem {
        path: Some(path.to_owned()),
        other: Some(EntryId(other)),
        ..about(one, "taken_live")
    };
    for (one, fact) in facts {
        for (path, value) in &fact.alone {
            match wanted.get(value) {
                Some((first, _)) => problems.push(taken(one, path, first.entry)),
                None => {
                    wanted.insert(value, (one, path));
                }
            }
        }
    }
    let values: Vec<&Taken> = wanted.keys().copied().collect();
    for (value, owner) in values::owners(db, work.to.id, &values).await? {
        let Some((one, path)) = wanted.get(&value) else {
            continue;
        };
        if owner != one.entry && !moving.contains(&(owner, value.1.as_str())) {
            problems.push(taken(one, path, owner));
        }
    }
    Ok(())
}

/// Two entries of the release may swap their addresses, because both move at the same moment.
async fn addresses(
    db: &mut ProjectDb,
    work: &Work,
    facts: &[(&Moving, Fact)],
    problems: &mut Vec<ReleaseProblem>,
) -> Result<Vec<Address>, Error> {
    let moving: BTreeSet<(Uuid, &str)> = work
        .entries
        .iter()
        .map(|one| (one.entry, one.language.as_str()))
        .collect();
    let mut wanted: BTreeMap<&Address, (&Moving, &str)> = BTreeMap::new();
    let taken = |one: &Moving, path: &str, other: Uuid| ReleaseProblem {
        path: Some(path.to_owned()),
        other: Some(EntryId(other)),
        ..about(one, "taken_live")
    };
    for (one, fact) in facts {
        let Some((path, address)) = &fact.address else {
            continue;
        };
        match wanted.get(address) {
            Some((first, _)) => problems.push(taken(one, path, first.entry)),
            None => {
                wanted.insert(address, (one, path));
            }
        }
    }
    let addresses: Vec<&Address> = wanted.keys().copied().collect();
    for (address, owner) in store::owners(db, work.to.id, &addresses).await? {
        let Some((one, path)) = wanted.get(&address) else {
            continue;
        };
        if owner != one.entry && !moving.contains(&(owner, address.1.as_str())) {
            problems.push(taken(one, path, owner));
        }
    }
    Ok(addresses.into_iter().cloned().collect())
}

/// With how many published entries lose a value.
pub async fn types_of(
    db: &mut ProjectDb,
    work: &Work,
    target: &Schema,
) -> Result<Vec<super::dto::TypeDifference>, Error> {
    use super::dto::FieldChange::{Gone, Retired};
    let mut found: Vec<_> = work
        .types
        .iter()
        .filter_map(|of| compare::difference(of, target.get(&of.key)))
        .collect();
    found.sort_by_cached_key(|of| of.name.to_lowercase());
    for of in found.iter_mut().filter(|of| of.kind != TypeKind::Component) {
        for field in &mut of.changes {
            if matches!(field.change, Retired | Gone) {
                let count = store::filled_in(db, work.to.id, &of.key, &field.slots).await?;
                field.filled_in = Some(count);
            }
        }
    }
    Ok(found)
}
