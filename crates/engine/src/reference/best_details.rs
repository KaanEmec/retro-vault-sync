//! Which of several values of a detail is the best one. Each detail has its own order of
//! sources in `data/best-details.toml`. A value that two independent databases share beats one
//! that stands alone, and a more exact value beats a vaguer one that it agrees with. What the
//! vault has from an imported library counts like a database of its own: nobody knows where it
//! came from, and this way it is only ever harder to replace.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::LazyLock;

use formats::model::Field;
use formats::names::title_key;
use serde::Deserialize;

/// The place of the vault's own value in the order of a detail.
const LIBRARY: &str = "library";

#[derive(Deserialize)]
struct Source {
    id: String,
    /// Sources with the same one took their details from one another.
    origin: String,
    #[serde(default)]
    list: String,
    keys: Vec<String>,
}

#[derive(Deserialize)]
struct Table {
    source: Vec<Source>,
    order: HashMap<String, Vec<String>>,
    same: HashMap<String, BTreeMap<String, Vec<String>>>,
}

struct Data {
    table: Table,
    /// The key of each other name with the key of the usual one, by `genre` and `maker`.
    usual: HashMap<String, HashMap<String, String>>,
}

static DATA: LazyLock<Data> = LazyLock::new(|| {
    // The file is part of the program, and every test of this module reads it.
    let table: Table = toml::from_str(include_str!("../../../../data/best-details.toml"))
        .unwrap_or_else(|e| panic!("data/best-details.toml: {e}"));
    let keys = |names: &BTreeMap<String, Vec<String>>| {
        let pairs = names.iter().flat_map(|(name, others)| {
            others.iter().map(move |other| (title_key(other), title_key(name)))
        });
        pairs.collect()
    };
    let usual = table.same.iter().map(|(kind, names)| (kind.clone(), keys(names))).collect();
    Data { table, usual }
});

/// A value that a database gives, in the app's form.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    /// The name of the database, such as `nplayers.ini`.
    pub database: String,
    pub value: String,
    /// Its [`source_of`].
    pub source: Option<usize>,
    /// Its place when the person put the databases in order themselves.
    pub place: Option<usize>,
}

/// The source in the data file that a list belongs to, by its name and its key of a detail.
pub fn source_of(list: &str, key: &str) -> Option<usize> {
    DATA.table.source.iter().position(|source| {
        let begins = list.get(..source.list.len());
        begins.is_some_and(|begin| begin.eq_ignore_ascii_case(&source.list))
            && source.keys.iter().any(|known| known == key)
    })
}

/// Whether the vault's own value of this detail is compared with the databases: its order names
/// the library.
pub fn is_compared(field: Field) -> bool {
    let order = DATA.table.order.get(field.as_str());
    order.is_some_and(|order| order.iter().any(|id| id == LIBRARY))
}

/// What a value says, apart from how it is written.
#[derive(Debug, Clone, PartialEq)]
pub enum Meaning {
    /// Year, month and day, as far as they are known.
    Date(Vec<u32>),
    /// The most players at once.
    Players(u32),
    /// The names in it, such as two makers.
    Names(BTreeSet<String>),
}

impl Meaning {
    pub fn of(field: Field, value: &str) -> Meaning {
        let known = match field {
            Field::ReleaseDate => date(value).map(Meaning::Date),
            Field::Players => {
                let numbers = value.split(|c: char| !c.is_ascii_digit());
                numbers.filter_map(|n| n.parse().ok()).max().map(Meaning::Players)
            }
            _ => None,
        };
        known.unwrap_or_else(|| Meaning::Names(names(field, value)))
    }

    /// The same text for the same meaning.
    pub fn key(&self) -> String {
        match self {
            Meaning::Date(parts) => parts.iter().map(u32::to_string).collect::<Vec<_>>().join("-"),
            Meaning::Players(most) => most.to_string(),
            Meaning::Names(names) => names.iter().cloned().collect::<Vec<_>>().join("/"),
        }
    }

    /// Whether both can be true. `1991` agrees with `1991-07-15`, and a genre with the same one
    /// and its subgenre.
    pub fn agrees(&self, other: &Meaning) -> bool {
        match (self, other) {
            (Meaning::Date(a), Meaning::Date(b)) => a.iter().zip(b).all(|(a, b)| a == b),
            (Meaning::Names(a), Meaning::Names(b)) => a.is_subset(b) || b.is_subset(a),
            _ => self == other,
        }
    }

    /// Whether it says more than one that it agrees with. Only dates do: a longer list of
    /// genres or makers isn't a better one.
    fn is_more_exact(&self, other: &Meaning) -> bool {
        matches!((self, other), (Meaning::Date(a), Meaning::Date(b)) if a.len() > b.len())
    }
}

/// Libraries write 1 January when they know only the year.
fn date(value: &str) -> Option<Vec<u32>> {
    let parts = value.split('T').next().unwrap_or_default().split('-');
    let parts: Vec<u32> = parts.map(|part| part.parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [year, 1, 1] => Some(vec![year]),
        [_, ..] => Some(parts),
        [] => None,
    }
}

/// The end of a company's name says nothing about which company it is.
const ENDINGS: [&str; 17] = [
    "co",
    "ltd",
    "inc",
    "corp",
    "corporation",
    "company",
    "limited",
    "llc",
    "gmbh",
    "sarl",
    "kk",
    "plc",
    "japan",
    "usa",
    "america",
    "europe",
    "of",
];

fn names(field: Field, value: &str) -> BTreeSet<String> {
    let kind = match field {
        Field::Genre => "genre",
        Field::Developer | Field::Publisher => "maker",
        // A series is one name, whatever is in it.
        _ => return BTreeSet::from([title_key(value)]),
    };
    let usual = DATA.usual.get(kind);
    let names = value.split(['/', ',', ';', '|']).map(|name| {
        let key = if kind == "maker" { maker_key(name) } else { title_key(name) };
        usual.and_then(|usual| usual.get(&key)).cloned().unwrap_or(key)
    });
    let names: BTreeSet<String> = names.filter(|name| !name.is_empty()).collect();
    if names.is_empty() { BTreeSet::from([title_key(value)]) } else { names }
}

/// `Capcom Co., Ltd.` and MAME's `Capcom (Romstar license)` are both `capcom`.
fn maker_key(name: &str) -> String {
    let name = name.split('(').next().unwrap_or_default().to_lowercase();
    let mut words: Vec<&str> = name.split(|c: char| c.is_whitespace() || c == '.').collect();
    words.retain(|word| !word.is_empty());
    while words.last().is_some_and(|word| ENDINGS.contains(word)) {
        words.pop();
    }
    title_key(&words.join(" "))
}

/// One value among those that are compared.
struct Candidate<'a> {
    meaning: Meaning,
    /// Who counts for it. `None` for a list whose origin nobody knows.
    origin: Option<&'a str>,
    /// Its place in the order of the detail, then in the person's order. Two lists that are
    /// equal in both are told apart by name, the last one first, which is the newer one of two
    /// versions. So the order in which databases were added never matters.
    rank: (usize, usize, Reverse<&'a str>, &'a str),
}

fn candidate(field: Field, said: &Said) -> Candidate<'_> {
    let source = said.source.map(|at| &DATA.table.source[at]);
    let order = DATA.table.order.get(field.as_str());
    let place = source
        .zip(order)
        .and_then(|(source, order)| order.iter().position(|id| *id == source.id))
        .unwrap_or(usize::MAX);
    Candidate {
        meaning: Meaning::of(field, &said.value),
        origin: source.map(|source| source.origin.as_str()),
        rank: (
            place,
            said.place.unwrap_or(usize::MAX),
            Reverse(said.database.as_str()),
            said.value.as_str(),
        ),
    }
}

/// The best one: shared by the most origins, then the first in the order, then a more exact one
/// that agrees with it.
fn best(all: &[Candidate]) -> Option<usize> {
    let shared = |one: &Candidate| {
        let agree = all.iter().filter(|other| one.meaning.agrees(&other.meaning));
        // One alone counts as one, also when nobody knows its origin.
        agree.filter_map(|other| other.origin).collect::<HashSet<_>>().len().max(1)
    };
    let key = |&at: &usize| (Reverse(shared(&all[at])), all[at].rank);
    let best = (0..all.len()).min_by_key(key)?;
    let found = &all[best].meaning;
    let exact = (0..all.len())
        .filter(|&at| all[at].meaning.agrees(found) && all[at].meaning.is_more_exact(found));
    exact.min_by_key(key).or(Some(best))
}

/// Puts what the databases say of a detail in order, the best value first and the others by
/// the order of their sources.
pub fn sort(field: Field, said: &mut [Said]) {
    let all: Vec<Candidate> = said.iter().map(|said| candidate(field, said)).collect();
    let first = best(&all);
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|&at| (Some(at) != first, all[at].rank));
    let sorted: Vec<Said> = order.into_iter().map(|at| said[at].clone()).collect();
    said.clone_from_slice(&sorted);
}

/// The value of the databases that is better than the one that the vault shows. `is_library`:
/// an imported library gave it, not a database.
pub fn better(field: Field, shown: &str, is_library: bool, said: &[Said]) -> Option<usize> {
    let mut all: Vec<Candidate> = said.iter().map(|said| candidate(field, said)).collect();
    let meaning = Meaning::of(field, shown);
    if is_library {
        let order = DATA.table.order.get(field.as_str())?;
        let place = order.iter().position(|id| id == LIBRARY).unwrap_or(usize::MAX);
        let rank = (place, 0, Reverse(""), shown);
        all.push(Candidate { meaning: meaning.clone(), origin: Some(LIBRARY), rank });
    }
    let found = best(&all).filter(|&at| at < said.len())?;
    let is_same =
        all[found].meaning.agrees(&meaning) && !all[found].meaning.is_more_exact(&meaning);
    (!is_same).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value of a list, as `(list, key, value)`.
    fn said(all: &[(&str, &str, &str)]) -> Vec<Said> {
        let one = |&(list, key, value): &(&str, &str, &str)| Said {
            database: list.into(),
            value: value.into(),
            source: source_of(list, key),
            place: None,
        };
        all.iter().map(one).collect()
    }

    const MAME: &str = "MAME 0.289";
    const FBNEO: &str = "FinalBurn Neo - Arcade Games";
    const CONSOLE: &str = "Nintendo - Super Nintendo Entertainment System";

    fn better_than(field: Field, shown: &str, all: &[(&str, &str, &str)]) -> Option<String> {
        let said = said(all);
        better(field, shown, true, &said).map(|at| said[at].value.clone())
    }

    #[test]
    fn every_order_names_details_and_sources_that_there_are() {
        for (field, order) in &DATA.table.order {
            assert!(Field::parse(field).is_some(), "{field}");
            for id in order.iter().filter(|id| *id != LIBRARY) {
                assert!(DATA.table.source.iter().any(|source| source.id == *id), "{field}: {id}");
            }
        }
    }

    #[test]
    fn a_list_is_known_by_its_name_and_its_keys() {
        let id = |list, key| source_of(list, key).map(|at| DATA.table.source[at].id.as_str());
        assert_eq!(id("mame", "year"), Some("mame"));
        assert_eq!(id(FBNEO, "manufacturer"), Some("fbneo"));
        assert_eq!(id("nplayers.ini", "NPlayers"), Some("nplayers"));
        assert_eq!(id("catver.ini", "Category"), Some("catver"));
        assert_eq!(id("Genre.ini", "genre"), Some("genre"));
        assert_eq!(id(CONSOLE, "genre"), Some("libretro"));
        assert_eq!(id("Somebody's list", "year"), None);
    }

    #[test]
    fn spellings_of_one_value_agree() {
        let same = [
            (Field::Players, "1-2", "2"),
            (Field::ReleaseDate, "1991", "1991-07-15"),
            (Field::ReleaseDate, "1991-01-01", "1991-07"),
            (Field::ReleaseDate, "1991-07-15T00:00:00", "1991-07-15"),
            (Field::Developer, "Capcom", "CAPCOM Co., Ltd."),
            (Field::Developer, "Capcom (Romstar license)", "Capcom USA, Inc."),
            (Field::Developer, "Raizing / Eighting", "8ing"),
            (Field::Publisher, "Nintendo", "Nintendo of America Inc."),
            (Field::Genre, "Shoot'em Up", "Shooter / Flying"),
            (Field::Genre, "Role-Playing (RPG)", "RPG"),
            (Field::Genre, "Racing, Driving", "racing"),
            (Field::Series, "Orbit Kite", "orbit-kite"),
        ];
        for (field, one, other) in same {
            let (one, other) = (Meaning::of(field, one), Meaning::of(field, other));
            assert!(one.agrees(&other) && other.agrees(&one), "{one:?} {other:?}");
        }
        let different = [
            (Field::Players, "1", "1-2"),
            (Field::ReleaseDate, "1991-07-15", "1991-07-16"),
            (Field::ReleaseDate, "1991", "1992-01-01"),
            (Field::Developer, "Data East", "Data West"),
            (Field::Developer, "Co. Ltd.", "Inc."),
            (Field::Genre, "Platform", "Puzzle"),
            (Field::Series, "Orbit", "Orbit Kite"),
        ];
        for (field, one, other) in different {
            let (one, other) = (Meaning::of(field, one), Meaning::of(field, other));
            assert!(!one.agrees(&other) && !other.agrees(&one), "{one:?} {other:?}");
        }
    }

    #[test]
    fn a_source_before_the_library_is_believed_alone_and_one_behind_it_is_not() {
        let year = |shown| better_than(Field::ReleaseDate, shown, &[(MAME, "year", "2001")]);
        assert_eq!(year("2002-05-01").as_deref(), Some("2001"));
        assert_eq!(year("2001-05-01"), None, "it agrees, and the library knows more");
        let coarse = [(CONSOLE, "releaseyear", "2001")];
        assert_eq!(better_than(Field::ReleaseDate, "2002", &coarse), None);
        assert_eq!(better_than(Field::Genre, "Puzzle", &[(CONSOLE, "genre", "Action")]), None);
        let unknown = [("Somebody's list", "year", "2001")];
        assert_eq!(better_than(Field::ReleaseDate, "2002", &unknown), None);
    }

    #[test]
    fn two_independent_databases_win_over_the_library_and_over_a_better_source() {
        let genre = [("catver.ini", "Category", "Maze"), (CONSOLE, "genre", "maze")];
        assert_eq!(better_than(Field::Genre, "Puzzle", &genre).as_deref(), Some("Maze"));
        // Both lists are AntoPISA's, so they are one opinion.
        let copied = [("catver.ini", "Category", "Maze"), ("genre.ini", "genre", "Maze")];
        assert_eq!(better_than(Field::Genre, "Puzzle", &copied), None);
        // The same with lists whose origin nobody knows.
        let unknown = [("One", "year", "1991"), ("Two", "year", "1991")];
        assert_eq!(better_than(Field::ReleaseDate, "1992", &unknown), None);

        // nplayers.ini comes first for the players, but it stands alone.
        let mut players = said(&[
            ("nplayers.ini", "NPlayers", "1-2"),
            (CONSOLE, "users", "1-4"),
            (MAME, "players", "1-4"),
        ]);
        sort(Field::Players, &mut players);
        let order: Vec<&str> = players.iter().map(|said| said.database.as_str()).collect();
        assert_eq!(order, [MAME, "nplayers.ini", CONSOLE]);
    }

    #[test]
    fn a_library_that_a_database_agrees_with_stays() {
        let all = [(MAME, "players", "1-4"), ("nplayers.ini", "NPlayers", "1-2")];
        assert_eq!(better_than(Field::Players, "2", &all), None);
        assert_eq!(better_than(Field::Players, "1-4", &all), None);
        assert_eq!(better_than(Field::Players, "1", &all).as_deref(), Some("1-2"));
    }

    #[test]
    fn a_more_exact_date_replaces_a_vaguer_one_that_it_agrees_with() {
        let all = [(MAME, "year", "1991"), ("Somebody's list", "year", "1991-07-15")];
        assert_eq!(better_than(Field::ReleaseDate, "1991", &all).as_deref(), Some("1991-07-15"));
        assert_eq!(
            better_than(Field::ReleaseDate, "1991-01-01", &all).as_deref(),
            Some("1991-07-15")
        );
        assert_eq!(better_than(Field::ReleaseDate, "1991-07-15", &all), None);
    }

    #[test]
    fn a_value_that_a_database_filled_gives_way_to_a_better_one_without_a_vote_of_its_own() {
        let all = said(&[(CONSOLE, "genre", "Action"), ("catver.ini", "Category", "Maze")]);
        assert_eq!(better(Field::Genre, "Action", false, &all), Some(1));
        assert_eq!(better(Field::Genre, "Maze", false, &all), None);
    }

    #[test]
    fn the_order_in_which_databases_were_added_changes_nothing_but_the_persons_order_does() {
        let mut all = said(&[
            ("One", "year", "1991"),
            ("Two", "year", "1992"),
            (CONSOLE, "releaseyear", "1993"),
            (FBNEO, "year", "1994"),
            (MAME, "year", "1995"),
        ]);
        let mut sorted = all.clone();
        sort(Field::ReleaseDate, &mut sorted);
        let values: Vec<&str> = sorted.iter().map(|said| said.value.as_str()).collect();
        assert_eq!(values, ["1995", "1994", "1993", "1992", "1991"]);
        for _ in 0..all.len() {
            all.rotate_left(1);
            let (mut one, mut other) = (all.clone(), all.iter().rev().cloned().collect::<Vec<_>>());
            sort(Field::ReleaseDate, &mut one);
            sort(Field::ReleaseDate, &mut other);
            assert_eq!((&one, &other), (&sorted, &sorted));
        }
        let mut ordered = said(&[("One", "year", "1991"), ("Two", "year", "1992")]);
        (ordered[0].place, ordered[1].place) = (Some(0), Some(1));
        sort(Field::ReleaseDate, &mut ordered);
        assert_eq!(ordered[0].value, "1991");
    }
}
