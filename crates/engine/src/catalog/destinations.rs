//! Destinations that the person asked the vault to remember: the place, the apps that read it,
//! and the games that go there. The games are rules, so that a new game of a chosen console, tag,
//! list or a new favourite belongs there too. A one-time export remembers nothing.

use super::search::{Filter, Sort};
use super::{Catalog, from_json, to_json};
use crate::drive::Volume;
use crate::export::{Request, Scope};
use crate::{Error, Result};
use rusqlite::Row;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
pub struct Destination {
    pub id: i64,
    pub name: String,
    /// The drive. Its mount is where it was when the place was last seen, or empty when that
    /// isn't known, such as for an export that was remembered while its card was away.
    pub volume: Volume,
    pub root: PathBuf,
    /// What each app that reads the place needs: target, folders, commands and the kinds of media
    /// left out. Without games and answers.
    pub apps: Vec<Request>,
    pub choice: Choice,
    pub remembered_at: String,
}

/// Which games go to a destination.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    pub rules: Vec<Rule>,
    /// Single games besides those of the rules.
    pub added: Vec<i64>,
    /// Games that stay away whatever the rules say.
    pub removed: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum Rule {
    /// Every game of a console.
    System {
        system: String,
    },
    Tag {
        tag: String,
    },
    Favourites,
    /// The games of a list. A list that was deleted has none.
    List {
        list: i64,
    },
}

fn destination(r: &Row) -> rusqlite::Result<Destination> {
    Ok(Destination {
        id: r.get("id")?,
        name: r.get("name")?,
        volume: Volume { id: r.get("volume")?, mount: r.get::<_, String>("mount")?.into() },
        root: r.get::<_, String>("root")?.into(),
        apps: from_json(&r.get::<_, String>("apps")?)?,
        choice: from_json(&r.get::<_, String>("choice")?)?,
        remembered_at: r.get("remembered_at")?,
    })
}

impl Catalog {
    /// Remembers a destination. Returns its id.
    pub fn add_destination(
        &self,
        name: &str,
        volume: &Volume,
        root: &Path,
        apps: &[Request],
        choice: &Choice,
    ) -> Result<i64> {
        let name = match name.trim() {
            "" => return Err(Error::Invalid("a destination needs a name".into())),
            name => name,
        };
        self.insert(
            "INSERT INTO destinations (name, volume, mount, root, apps, choice)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            (
                name,
                &volume.id,
                volume.mount.to_string_lossy(),
                root.to_string_lossy(),
                to_json(&apps)?,
                to_json(choice)?,
            ),
        )
    }

    /// Every remembered destination, in the order they were remembered.
    pub fn destinations(&self) -> Result<Vec<Destination>> {
        self.rows("SELECT * FROM destinations ORDER BY id", [], destination)
    }

    pub fn destination(&self, id: i64) -> Result<Destination> {
        let found = self.rows("SELECT * FROM destinations WHERE id = ?1", [id], destination)?;
        found.into_iter().next().ok_or_else(gone)
    }

    pub fn set_choice(&self, id: i64, choice: &Choice) -> Result<()> {
        let sql = "UPDATE destinations SET choice = ?2 WHERE id = ?1";
        if self.execute(sql, (id, to_json(choice)?))? == 0 {
            return Err(gone());
        }
        Ok(())
    }

    /// Notes where a destination is now. The folders of its apps on the same drive move along.
    pub fn move_destination(&self, id: i64, volume: &Volume, root: &Path) -> Result<()> {
        self.batch(|| {
            let old = self.destination(id)?;
            // A mount without a parent is unknown, or the computer's own drive that holds all.
            let mount = &old.volume.mount;
            let moved = |path: &Path| match (path.strip_prefix(&old.root), path.strip_prefix(mount))
            {
                (Ok(below), _) => root.join(below),
                (_, Ok(below)) if mount.parent().is_some() => volume.mount.join(below),
                _ => path.to_path_buf(),
            };
            let mut apps = old.apps;
            for app in &mut apps {
                app.root = moved(&app.root);
                app.folders.values_mut().for_each(|folder| *folder = moved(folder));
            }
            self.execute(
                "UPDATE destinations SET volume = ?2, mount = ?3, root = ?4, apps = ?5
                 WHERE id = ?1",
                (
                    id,
                    &volume.id,
                    volume.mount.to_string_lossy(),
                    root.to_string_lossy(),
                    to_json(&apps)?,
                ),
            )?;
            Ok(())
        })
    }

    /// The games of a choice as one export takes them: whole consoles, and the games of the other
    /// rules as single ones.
    pub fn scope_of(&self, choice: &Choice) -> Result<Scope> {
        self.read(|| {
            let mut scope = Scope { removed: choice.removed.clone(), ..Scope::default() };
            let mut added = BTreeSet::new();
            let matching = |filter: Filter| self.list_ids(&filter, Sort::Title, false);
            for rule in &choice.rules {
                match rule {
                    Rule::System { system } => scope.systems.push(system.clone()),
                    Rule::Tag { tag } => added
                        .extend(matching(Filter { tag: Some(tag.clone()), ..Filter::default() })?),
                    Rule::Favourites => {
                        added.extend(matching(Filter { favorite: true, ..Filter::default() })?)
                    }
                    Rule::List { list } if self.has_list(*list)? => {
                        added.extend(self.list_games(*list)?)
                    }
                    Rule::List { .. } => {}
                }
            }
            added.extend(&choice.added);
            scope.added = added.into_iter().collect();
            Ok(scope)
        })
    }

    /// A rule for a tag follows it when it is renamed.
    pub(super) fn follow_tag(&self, old: &str, new: &str) -> Result<()> {
        for mut destination in self.destinations()? {
            let mut renamed = false;
            for rule in &mut destination.choice.rules {
                if let Rule::Tag { tag } = rule
                    && tag.eq_ignore_ascii_case(old)
                {
                    (*tag, renamed) = (new.into(), true);
                }
            }
            if renamed {
                self.set_choice(destination.id, &destination.choice)?;
            }
        }
        Ok(())
    }

    fn has_list(&self, list: i64) -> Result<bool> {
        Ok(!self.rows("SELECT 1 FROM game_lists WHERE id = ?1", [list], |_| Ok(()))?.is_empty())
    }
}

fn gone() -> Error {
    Error::Refused("this destination is no longer remembered".into())
}
