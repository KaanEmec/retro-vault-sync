//! Destinations that the person asked the vault to remember: the place, the apps that read it,
//! and the games that go there. The games are rules, so that a new game of a chosen console, tag,
//! list or a new favourite belongs there too. A one-time export remembers nothing.

use super::search::{Filter, Sort};
use super::{CHUNK, Catalog, from_json, id_list, to_json};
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
    /// Of the last export to it, as the app's record there has it. A card copied before that
    /// export has an older one. `None` when the export came from an earlier version.
    pub token: Option<String>,
    pub remembered_at: String,
    /// When its last export finished, or when it was remembered.
    pub exported_at: String,
}

/// What waits for a destination, counted from the vault alone: the games chosen now against
/// those chosen at its last export, and those of both that the vault changed since. The review
/// counts again with what is on the card.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Waiting {
    pub added: usize,
    pub gone: usize,
    pub changed: usize,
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

const SELECT: &str = "SELECT destinations.*, exported_at FROM destinations
                      LEFT JOIN destination_exports ON destination_id = id";

fn destination(r: &Row) -> rusqlite::Result<Destination> {
    Ok(Destination {
        id: r.get("id")?,
        name: r.get("name")?,
        volume: Volume { id: r.get("volume")?, mount: r.get::<_, String>("mount")?.into() },
        root: r.get::<_, String>("root")?.into(),
        apps: from_json(&r.get::<_, String>("apps")?)?,
        choice: from_json(&r.get::<_, String>("choice")?)?,
        token: r.get("token")?,
        exported_at: r.get::<_, Option<String>>("exported_at")?.unwrap_or(r.get("remembered_at")?),
        remembered_at: r.get("remembered_at")?,
    })
}

impl Destination {
    /// Whether it is at this folder on the drive with this id. A drive without an id of its own
    /// says nothing against it.
    pub fn is_at(&self, root: &Path, drive: &str) -> bool {
        self.root == root && self.volume.is_drive(drive) != Some(false)
    }
}

impl Catalog {
    /// Remembers a destination. Returns its id.
    pub fn add_destination(
        &self,
        name: &str,
        volume: &Volume,
        root: &Path,
        token: Option<&str>,
        apps: &[Request],
        choice: &Choice,
    ) -> Result<i64> {
        let name = match name.trim() {
            "" => return Err(Error::Invalid("a destination needs a name".into())),
            name => name,
        };
        self.batch(|| {
            let id = self.insert(
                "INSERT INTO destinations (name, volume, mount, root, token, apps, choice)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                (
                    name,
                    &volume.id,
                    volume.mount.to_string_lossy(),
                    root.to_string_lossy(),
                    token,
                    to_json(&apps)?,
                    to_json(choice)?,
                ),
            )?;
            self.take_token(id, token)?;
            let scope = self.scope_of(choice)?;
            self.note_vault_values(id, &scope)?;
            self.note_exported(id, &scope)?;
            Ok(id)
        })
    }

    /// A token proves one card, so only one destination has it.
    fn take_token(&self, id: i64, token: Option<&str>) -> Result<()> {
        let sql = "UPDATE destinations SET token = NULL WHERE token = ?1 AND id != ?2";
        self.execute(sql, (token, id))?;
        Ok(())
    }

    /// Every remembered destination, in the order they were remembered.
    pub fn destinations(&self) -> Result<Vec<Destination>> {
        self.rows(&format!("{SELECT} ORDER BY id"), [], destination)
    }

    pub fn destination(&self, id: i64) -> Result<Destination> {
        let found = self.rows(&format!("{SELECT} WHERE id = ?1"), [id], destination)?;
        found.into_iter().next().ok_or_else(gone)
    }

    pub fn set_choice(&self, id: i64, choice: &Choice) -> Result<()> {
        let sql = "UPDATE destinations SET choice = ?2 WHERE id = ?1";
        if self.execute(sql, (id, to_json(choice)?))? == 0 {
            return Err(gone());
        }
        Ok(())
    }

    /// Forgets a destination, with what it showed of each game. Nothing else names it.
    pub fn forget_destination(&self, id: i64) -> Result<()> {
        // `destination_seen` goes along with it. The copies of its saves stay.
        self.batch(|| {
            if self.execute("DELETE FROM destinations WHERE id = ?1", [id])? == 0 {
                return Err(gone());
            }
            self.execute("DELETE FROM save_seen WHERE origin = ?1", [format!("destination:{id}")])?;
            Ok(())
        })
    }

    /// The apps that read a destination, such as with emulators chosen for them.
    pub fn set_apps(&self, id: i64, apps: &[Request]) -> Result<()> {
        let sql = "UPDATE destinations SET apps = ?2 WHERE id = ?1";
        if self.execute(sql, (id, to_json(&apps)?))? == 0 {
            return Err(gone());
        }
        Ok(())
    }

    /// Notes where a destination is now, and the token of the app's record there. On the same
    /// drive the folders of its apps on it move along. On another drive only those below the root
    /// do, and the others are returned for the person to check.
    pub fn move_destination(
        &self,
        id: i64,
        volume: &Volume,
        root: &Path,
        token: Option<&str>,
    ) -> Result<Vec<PathBuf>> {
        self.batch(|| {
            let old = self.destination(id)?;
            let mount = &old.volume.mount;
            let is_unknown = mount.as_os_str().is_empty();
            let is_same = old.volume.is_drive(&volume.id).unwrap_or(*mount == volume.mount);
            // The computer's own drive at `/` holds the folders of the other drives, too. A drive
            // letter of Windows holds only its own.
            let holds_all = mount == Path::new("/");
            let same_drive = is_same && !is_unknown && !holds_all;
            let mut left = Vec::new();
            let mut moved = |path: &mut PathBuf| {
                if let Ok(below) = path.strip_prefix(&old.root) {
                    *path = root.join(below);
                } else if let Some(below) = path.strip_prefix(mount).ok().filter(|_| same_drive) {
                    *path = volume.mount.join(below);
                } else if !is_same || is_unknown {
                    left.push(path.clone());
                }
            };
            let mut apps = old.apps;
            for app in &mut apps {
                moved(&mut app.root);
                app.folders.values_mut().for_each(&mut moved);
            }
            self.execute(
                "UPDATE destinations SET volume = ?2, mount = ?3, root = ?4, token = ?5, apps = ?6
                 WHERE id = ?1",
                (
                    id,
                    &volume.id,
                    volume.mount.to_string_lossy(),
                    root.to_string_lossy(),
                    token,
                    to_json(&apps)?,
                ),
            )?;
            self.take_token(id, token)?;
            Ok(left)
        })
    }

    /// The remembered destination whose card carries this token.
    pub(crate) fn with_token(&self, token: &str) -> Result<Option<Destination>> {
        let found = self.rows(&format!("{SELECT} WHERE token = ?1"), [token], destination)?;
        Ok(found.into_iter().next())
    }

    /// An export replaced the token at this folder on this drive: the destination there that had
    /// it has the new one. A copy elsewhere takes the token from nobody.
    pub(crate) fn pass_token(
        &self,
        before: &str,
        token: &str,
        (root, drive): (&Path, &str),
    ) -> Result<()> {
        if let Some(found) = self.with_token(before)?.filter(|found| found.is_at(root, drive)) {
            self.execute("UPDATE destinations SET token = ?2 WHERE id = ?1", (found.id, token))?;
        }
        Ok(())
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

    /// An update of a destination begins, with what the vault changed until now. A change that
    /// comes while it writes marks its game anew and goes on waiting.
    pub(crate) fn note_begun(&self, id: i64) -> Result<()> {
        let sql =
            "UPDATE destination_games SET changed = 2 WHERE destination_id = ?1 AND changed = 1";
        self.execute(sql, [id])?;
        Ok(())
    }

    /// An export to a destination finished with these games chosen. Nothing for one that was
    /// forgotten meanwhile.
    pub(crate) fn note_exported(&self, id: i64, scope: &Scope) -> Result<()> {
        self.batch(|| {
            let sql = format!(
                "DELETE FROM destination_games WHERE destination_id = ?1
                   AND (changed != 1 OR release_id NOT IN (SELECT id FROM releases WHERE {CHOSEN}))"
            );
            self.execute(&sql, chosen_params(id, scope))?;
            let sql = format!(
                "INSERT OR IGNORE INTO destination_games (destination_id, release_id)
                 SELECT ?1, id FROM releases
                 WHERE {CHOSEN} AND EXISTS (SELECT 1 FROM destinations WHERE id = ?1)"
            );
            self.execute(&sql, chosen_params(id, scope))?;
            let sql = "INSERT OR REPLACE INTO destination_exports (destination_id, exported_at)
                       SELECT ?1, strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                       WHERE EXISTS (SELECT 1 FROM destinations WHERE id = ?1)";
            self.execute(sql, [id])?;
            Ok(())
        })
    }

    /// The games of a destination's last export are those that the vault had at `started`. One added
    /// since waits.
    pub(crate) fn note_added_since(&self, id: i64, started: &str) -> Result<()> {
        let sql = "DELETE FROM destination_games WHERE destination_id = ?1
                     AND release_id IN (SELECT id FROM releases WHERE added_at > ?2)";
        self.execute(sql, (id, started))?;
        Ok(())
    }

    /// The card of a destination holds none of its games as far as the vault knows, such as a new
    /// one, so that all of them wait.
    pub(crate) fn forget_games(&self, id: i64) -> Result<()> {
        self.execute("DELETE FROM destination_games WHERE destination_id = ?1", [id])?;
        Ok(())
    }

    /// Notes that the vault changed these games, so that destinations that have them wait. Not
    /// the destination `from` whose values they are now.
    pub(super) fn note_changed(&self, releases: &[i64], from: Option<i64>) -> Result<()> {
        for chunk in releases.chunks(CHUNK) {
            self.execute(
                "UPDATE destination_games SET changed = 1
                 WHERE changed != 1 AND destination_id IS NOT ?2
                   AND release_id IN (SELECT value FROM json_each(?1))",
                (id_list(chunk), from),
            )?;
        }
        Ok(())
    }

    /// What waits for a destination since its last export. One pass over the games, with the
    /// choice's rules in the query: a rule such as Favourites can take most of the vault, and a
    /// list of all their ids takes long to make and to read.
    pub fn waiting(&self, id: i64) -> Result<Waiting> {
        self.read(|| {
            let choice = self.destination(id)?.choice;
            let sql = format!(
                "SELECT count(*), count(release_id), count(nullif(changed, 0)),
                        (SELECT count(*) FROM destination_games WHERE destination_id = ?1)
                 FROM releases LEFT JOIN destination_games
                   ON destination_id = ?1 AND release_id = releases.id
                 WHERE {BY_RULES}"
            );
            let params = self.rule_params(id, &choice)?;
            let (chosen, both, changed, there): (usize, usize, usize, usize) =
                self.rows(&sql, params, |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?[0];
            Ok(Waiting { added: chosen - both, gone: there - both, changed })
        })
    }

    /// The parameters of [`BY_RULES`].
    fn rule_params(&self, id: i64, choice: &Choice) -> Result<RuleParams> {
        let (mut systems, mut tags, mut favourites) = (Vec::new(), Vec::new(), false);
        let mut singles = choice.added.clone();
        for rule in &choice.rules {
            match rule {
                Rule::System { system } => systems.push(system.clone()),
                Rule::Tag { tag } => tags.push(tag.clone()),
                Rule::Favourites => favourites = true,
                Rule::List { list } if self.has_list(*list)? => {
                    singles.extend(self.list_games(*list)?)
                }
                Rule::List { .. } => {}
            }
        }
        let names = |names: Vec<String>| serde_json::Value::from(names).to_string();
        Ok((
            id,
            names(systems),
            id_list(&singles),
            favourites,
            id_list(&choice.removed),
            names(tags),
        ))
    }

    /// How many destinations have something waiting. Cheaper than [`Catalog::waiting`] for each:
    /// a game that the vault changed since waits whether it is chosen or not, and the others
    /// wait only when the chosen games differ in number from those of the last export or some of
    /// them aren't of it.
    pub fn destinations_waiting(&self) -> Result<usize> {
        self.read(|| {
            let mut count = 0;
            for id in self.rows("SELECT id FROM destinations", [], |r| r.get::<_, i64>(0))? {
                let changed =
                    "SELECT 1 FROM destination_games WHERE destination_id = ?1 AND changed";
                if !self.rows(changed, [id], |_| Ok(()))?.is_empty() {
                    count += 1;
                    continue;
                }
                let Waiting { added, gone, .. } = self.waiting(id)?;
                count += usize::from(added + gone > 0);
            }
            Ok(count)
        })
    }

    /// The choice of a destination once its person ticked these games in the review of an update
    /// (D-116). Its rules other than whole consoles stay, and their games that the person took out
    /// stay away. Asked when the update begins: a game that becomes a favourite later wasn't taken
    /// out.
    pub(crate) fn choice_with(&self, id: i64, scope: &Scope) -> Result<Choice> {
        self.read(|| {
            let old = self.destination(id)?.choice;
            let others: Vec<Rule> =
                old.rules.into_iter().filter(|rule| !matches!(rule, Rule::System { .. })).collect();
            let of_rules =
                self.scope_of(&Choice { rules: others.clone(), ..Choice::default() })?.added;
            // Games of those rules that the scope doesn't take.
            let left_out: Vec<i64> = self.rows(
                "SELECT value FROM json_each(?1)
                 WHERE value NOT IN (SELECT value FROM json_each(?2))
                   AND value NOT IN (SELECT id FROM releases
                                     WHERE system IN (SELECT value FROM json_each(?3))
                                       AND id NOT IN (SELECT value FROM json_each(?4)))",
                (
                    id_list(&of_rules),
                    id_list(&scope.added),
                    serde_json::Value::from(scope.systems.clone()).to_string(),
                    id_list(&scope.removed),
                ),
                |r| r.get(0),
            )?;
            let systems =
                scope.systems.iter().map(|system| Rule::System { system: system.clone() });
            let of_rules: BTreeSet<i64> = of_rules.into_iter().collect();
            let removed: BTreeSet<i64> = scope.removed.iter().copied().chain(left_out).collect();
            Ok(Choice {
                rules: systems.chain(others).collect(),
                added: scope.added.iter().copied().filter(|id| !of_rules.contains(id)).collect(),
                removed: removed.into_iter().collect(),
            })
        })
    }

    /// The destination keeps a choice of [`Catalog::choice_with`] for later updates. Its rules
    /// other than whole consoles are those of now, as a tag may have a new name.
    pub(crate) fn keep_choice(&self, id: i64, choice: Choice) -> Result<()> {
        self.batch(|| {
            let is_system = |rule: &Rule| matches!(rule, Rule::System { .. });
            let now =
                self.destination(id)?.choice.rules.into_iter().filter(|rule| !is_system(rule));
            let rules = choice.rules.into_iter().filter(is_system).chain(now).collect();
            self.set_choice(id, &Choice { rules, ..choice })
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

/// The games of a scope, from `releases`, with [`chosen_params`].
const CHOSEN: &str = "kind != 'needed'
    AND (system IN (SELECT value FROM json_each(?2)) OR id IN (SELECT value FROM json_each(?3)))
    AND id NOT IN (SELECT value FROM json_each(?4))";

/// The games of a choice, from `releases`, by its rules, with [`Catalog::rule_params`]: as
/// [`Catalog::scope_of`] finds them. The `+` keeps SQLite from looking each rule up in an index
/// and joining the results, which takes three times as long as reading every game once.
const BY_RULES: &str = "kind != 'needed'
    AND (+system IN (SELECT value FROM json_each(?2)) OR +id IN (SELECT value FROM json_each(?3))
         OR (?4 AND +id IN (SELECT release_id FROM listing WHERE favorite))
         OR +id IN (SELECT release_id FROM release_tags JOIN tags ON tags.id = tag_id
                    WHERE name IN (SELECT value FROM json_each(?6))))
    AND +id NOT IN (SELECT value FROM json_each(?5))";

/// The destination, its consoles, single games and those of its lists, whether it takes the
/// favourites, the games it leaves out and its tags.
type RuleParams = (i64, String, String, bool, String, String);

fn chosen_params(id: i64, scope: &Scope) -> (i64, String, String, String) {
    let systems = serde_json::Value::from(scope.systems.clone()).to_string();
    (id, systems, id_list(&scope.added), id_list(&scope.removed))
}

fn gone() -> Error {
    Error::Refused("this destination is no longer remembered".into())
}
