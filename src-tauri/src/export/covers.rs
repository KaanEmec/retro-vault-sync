//! Which covers an export takes where a game has several.

use crate::error::Result;
use engine::catalog::releases::Media;
use engine::export::Plan;
use engine::vault::Vault;
use formats::model::MediaType;
use formats::paths::file_name;
use serde::Serialize;
use std::collections::HashMap;

const COVERS: usize = 100;

/// Games whose cover isn't simply the first one of their source.
#[derive(Debug, Default, Serialize)]
pub struct Covers {
    pub total: usize,
    /// The first of them.
    pub rows: Vec<ChosenCover>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct ChosenCover {
    pub game: String,
    pub cover: String,
    /// The person made it the main one. Otherwise the main one can't be used.
    pub chosen: bool,
}

pub fn covers(vault: &Vault, plan: &Plan) -> Result<Covers> {
    let games: Vec<i64> = plan.covers.iter().map(|cover| cover.release).collect();
    let releases = vault.catalog.releases(&games)?;
    let main: HashMap<i64, &Media> = releases
        .iter()
        .filter_map(|game| {
            let is_cover = |media: &&Media| media.kind == MediaType::Cover && media.is_main;
            Some((game.id, game.media.iter().find(is_cover)?))
        })
        .collect();
    let mut covers = Covers::default();
    for used in &plan.covers {
        let is_main = main.get(&used.release).filter(|main| main.file.path == used.cover);
        if is_main.is_some_and(|main| !main.chosen) {
            continue;
        }
        covers.total += 1;
        if covers.rows.len() < COVERS {
            covers.rows.push(ChosenCover {
                game: used.title.clone(),
                cover: file_name(&used.cover).into(),
                chosen: is_main.is_some(),
            });
        }
    }
    Ok(covers)
}
