//! An invented LaunchBox library to import: four platforms with tiny games in a folder beside
//! LaunchBox, as LaunchBox writes them, each with a cover in a region folder.

use std::fmt::Write;
use std::path::Path;

const PLATFORMS: [(&str, &str); 4] = [
    ("Nintendo Entertainment System", "nes"),
    ("Super Nintendo Entertainment System", "sfc"),
    ("Nintendo Game Boy", "gb"),
    ("Sega Genesis", "md"),
];

/// No known BIOS has this size. A game of 512 bytes would be read and hashed as if it were one.
const SIZE: usize = 3000;

/// LaunchBox in `root/LaunchBox`, the games in `root/Roms`.
pub fn write(root: &Path, games: usize) {
    let mut rows = String::from("<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n");
    for (at, (platform, kind)) in PLATFORMS.into_iter().enumerate() {
        let _ = write!(rows, "  <Platform>\r\n    <Name>{platform}</Name>\r\n  </Platform>\r\n");
        let mut list =
            String::from("<?xml version=\"1.0\" standalone=\"yes\"?>\r\n<LaunchBox>\r\n");
        for game in (at..games).step_by(PLATFORMS.len()) {
            let name = format!("Box Game {game}");
            fixtures::write(
                root,
                &format!("Roms/{kind}/{name}.{kind}"),
                &fixtures::bytes(game as u64, SIZE),
            );
            let cover =
                format!("LaunchBox/Images/{platform}/Box - Front/North America/{name}-01.png");
            fixtures::write(root, &cover, &fixtures::png(4, 4, [1, 2, 3]));
            let _ = write!(
                list,
                "  <Game>\r\n    <ApplicationPath>..\\Roms\\{kind}\\{name}.{kind}</ApplicationPath>\r\n    \
                 <ID>00000000-0000-4000-8000-{game:012}</ID>\r\n    <Platform>{platform}</Platform>\r\n    \
                 <Title>{name}</Title>\r\n    <Genre>Puzzle; Action</Genre>\r\n    \
                 <StarRatingFloat>3.5</StarRatingFloat>\r\n    <PlayTime>60</PlayTime>\r\n    \
                 <ReleaseDate>1991-04-0{}T00:00:00-05:00</ReleaseDate>\r\n  </Game>\r\n",
                game % 9 + 1
            );
        }
        list.push_str("</LaunchBox>");
        fixtures::write(root, &format!("LaunchBox/Data/Platforms/{platform}.xml"), list.as_bytes());
    }
    rows.push_str("</LaunchBox>");
    fixtures::write(root, "LaunchBox/Data/Platforms.xml", rows.as_bytes());
}
