//! Folders are only for people. The address of a file does not change when it moves.

use std::collections::BTreeMap;

use super::dto::Folder;
use crate::{
    error::Error,
    modules::{
        auth::domain::ids::UserId,
        projects::{access::ProjectDb, ids::FolderId},
    },
};

pub const MOST: usize = 500;
const DEEPEST: usize = 8;

/// All folders of a project, with the files that lie directly in each.
pub async fn all(db: &mut ProjectDb) -> Result<Vec<Folder>, Error> {
    let folders = sqlx::query_as(
        "select f.id, f.parent_id as parent, f.name,
                (select count(*) from media m where m.project_id = f.project_id and m.folder_id = f.id
                 and m.state = 'ready' and m.deleted_at is null and m.replaces is null) as files
         from media_folders f where f.project_id = $1 order by lower(f.name), f.id",
    );
    Ok(folders.bind(db.project).fetch_all(&mut **db).await?)
}

pub async fn exists(db: &mut ProjectDb, id: FolderId) -> Result<bool, Error> {
    let there = sqlx::query_scalar(
        "select exists (select 1 from media_folders where project_id = $1 and id = $2)",
    );
    Ok(there.bind(db.project).bind(id).fetch_one(&mut **db).await?)
}

/// The whole tree. Whoever changes it holds the project alone, so it stays as it was read.
pub struct Tree(BTreeMap<FolderId, (Option<FolderId>, String)>);

impl Tree {
    pub fn new(folders: &[Folder]) -> Self {
        let folders = folders.iter();
        Self(
            folders
                .map(|folder| (folder.id, (folder.parent, folder.name.to_lowercase())))
                .collect(),
        )
    }

    pub fn has(&self, id: FolderId) -> bool {
        self.0.contains_key(&id)
    }

    /// How many folders lie above, with this one. `None` for a circle.
    fn depth(&self, mut at: Option<FolderId>, without: Option<FolderId>) -> Option<usize> {
        let mut depth = 0;
        while let Some(id) = at {
            depth += 1;
            if depth > MOST || Some(id) == without {
                return None;
            }
            at = self.0.get(&id)?.0;
        }
        Some(depth)
    }

    /// The longest way down, with this one.
    fn height(&self, id: FolderId) -> usize {
        let below = self
            .0
            .iter()
            .filter(|(_, (parent, _))| *parent == Some(id))
            .map(|(child, _)| self.height(*child));
        1 + below.max().unwrap_or(0)
    }

    /// Whether a folder with this name may stand there. `moving` is the one that is moved or renamed.
    pub fn fits(
        &self,
        moving: Option<FolderId>,
        parent: Option<FolderId>,
        name: &str,
    ) -> Result<(), (&'static str, &'static str)> {
        if parent.is_some_and(|parent| !self.has(parent)) {
            return Err(("parent", "unknown"));
        }
        let above = self
            .depth(parent, moving)
            .ok_or(("parent", "inside_itself"))?;
        if above + moving.map_or(1, |id| self.height(id)) > DEEPEST {
            return Err(("parent", "too_deep"));
        }
        let name = name.to_lowercase();
        let taken = self
            .0
            .iter()
            .any(|(id, (place, other))| Some(*id) != moving && *place == parent && *other == name);
        if taken {
            Err(("name", "taken"))
        } else {
            Ok(())
        }
    }

    pub fn of(&self, id: FolderId) -> Option<Option<FolderId>> {
        self.0.get(&id).map(|(parent, _)| *parent)
    }

    /// Whether everything in a folder could move up without two folders of the same name.
    pub fn can_go(&self, id: FolderId) -> bool {
        let Some(parent) = self.of(id) else {
            return false;
        };
        let names = |place: Option<FolderId>| {
            self.0
                .iter()
                .filter(move |(other, (above, _))| **other != id && *above == place)
                .map(|(_, (_, name))| name)
        };
        !names(Some(id)).any(|name| names(parent).any(|other| other == name))
    }
}

pub async fn add(
    db: &mut ProjectDb,
    name: &str,
    parent: Option<FolderId>,
    who: UserId,
) -> Result<FolderId, Error> {
    let id = FolderId::new();
    sqlx::query("insert into media_folders (project_id, id, parent_id, name, created_by) values ($1, $2, $3, $4, $5)")
        .bind(db.project)
        .bind(id)
        .bind(parent)
        .bind(name)
        .bind(who)
        .execute(&mut **db)
        .await?;
    Ok(id)
}

pub async fn change(
    db: &mut ProjectDb,
    id: FolderId,
    name: &str,
    parent: Option<FolderId>,
) -> Result<(), Error> {
    sqlx::query(
        "update media_folders set name = $3, parent_id = $4 where project_id = $1 and id = $2",
    )
    .bind(db.project)
    .bind(id)
    .bind(name)
    .bind(parent)
    .execute(&mut **db)
    .await?;
    Ok(())
}

/// What lies in it moves up, also what is in the trash. No file is lost with its folder.
pub async fn delete(
    db: &mut ProjectDb,
    id: FolderId,
    parent: Option<FolderId>,
) -> Result<(), Error> {
    for text in [
        "update media set folder_id = $3 where project_id = $1 and folder_id = $2",
        "update media_folders set parent_id = $3 where project_id = $1 and parent_id = $2",
    ] {
        sqlx::query(text)
            .bind(db.project)
            .bind(id)
            .bind(parent)
            .execute(&mut **db)
            .await?;
    }
    sqlx::query("delete from media_folders where project_id = $1 and id = $2")
        .bind(db.project)
        .bind(id)
        .execute(&mut **db)
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_never_lands_in_itself_or_too_deep() {
        let ids: Vec<_> = (0..8).map(|_| FolderId::new()).collect();
        let mut folders = Vec::new();
        for (at, id) in ids.iter().enumerate() {
            folders.push(Folder {
                id: *id,
                parent: at.checked_sub(1).map(|above| ids[above]),
                name: format!("F{at}"),
                files: 0,
            });
        }
        let tree = Tree::new(&folders);
        let inside = Err(("parent", "inside_itself"));
        assert_eq!(tree.fits(Some(ids[1]), Some(ids[1]), "x"), inside);
        assert_eq!(tree.fits(Some(ids[1]), Some(ids[4]), "x"), inside);
        assert_eq!(
            tree.fits(None, Some(ids[7]), "x"),
            Err(("parent", "too_deep"))
        );
        assert_eq!(tree.fits(None, Some(ids[6]), "x"), Ok(()));
        assert_eq!(tree.fits(None, Some(ids[6]), "f7"), Err(("name", "taken")));
        assert_eq!(tree.fits(Some(ids[7]), Some(ids[6]), "f7"), Ok(()));
        assert_eq!(tree.fits(Some(ids[3]), None, "x"), Ok(()));
        assert_eq!(
            tree.fits(None, Some(FolderId::new()), "x"),
            Err(("parent", "unknown"))
        );
        assert!(tree.can_go(ids[3]));
        folders[2].name = "f0".into();
        folders[1].name = "f0".into();
        folders[0].name = "f0".into();
        assert!(tree.can_go(ids[7]));
        folders.push(Folder {
            id: FolderId::new(),
            parent: Some(ids[0]),
            name: "F2".into(),
            files: 0,
        });
        folders[2].name = "f2".into();
        assert!(!Tree::new(&folders).can_go(ids[1]));
    }
}
