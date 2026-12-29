//! What a file type says by itself.
pub fn is_game(extension: &str) -> bool {
    matches!(
        extension,
        "nes"
            | "sfc"
            | "smc"
            | "gb"
            | "gbc"
            | "gba"
            | "md"
            | "chd"
            | "iso"
            | "bin"
            | "img"
            | "zip"
            | "7z"
            | "exe"
            | "com"
            | "adf"
            | "nsp"
            | "cue"
    )
}
pub fn only_console(extension: &str) -> Option<&'static str> {
    match extension {
        "nes" => Some("nes"),
        "gba" => Some("gba"),
        "sfc" => Some("snes"),
        _ => None,
    }
}
/// Cartridges come alone, so a number in their name is part of a series.
pub fn is_cartridge(extension: &str) -> bool {
    matches!(extension, "nes" | "sfc" | "smc")
}
