use std::path::PathBuf;
use std::process::ExitCode;

fn run(folder: PathBuf, output: PathBuf) -> gamedb::Result<()> {
    let summary = gamedb::build(&folder, &output)?;
    let mut name = output.clone().into_os_string();
    name.push(".gz");
    let compressed = PathBuf::from(name);
    gamedb::compress(&output, &compressed)?;
    for list in &summary.skipped {
        println!("no console known, left out: {list}");
    }
    for (system, games) in &summary.games {
        println!("{system}\t{games}");
    }
    println!("{} lists, {} games", summary.lists, summary.games.values().sum::<usize>());
    for path in [&output, &compressed] {
        let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        println!("{}\t{size} bytes\tsha256 {}", path.display(), gamedb::sha256(path)?);
    }
    Ok(())
}

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (Some(folder), Some(output), None) = (args.next(), args.next(), args.next()) else {
        eprintln!("usage: gamedb <folder of lists> <output.sqlite>");
        eprintln!(
            "The folder holds mame/, no-intro/, redump/ and retool/. See data/build/gamedb-download.sh."
        );
        return ExitCode::FAILURE;
    };
    match run(folder.into(), output.into()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
