//! Region and language codes of the naming conventions.

/// Full region names and their unambiguous synonyms, comma separated.
pub fn full_regions(inner: &str) -> Option<Vec<&'static str>> {
    inner
        .split(',')
        .map(|part| {
            let part = part.trim();
            if let Some(region) = REGIONS.iter().find(|r| **r == part) {
                return Some(*region);
            }
            Some(match part {
                "US" | "North America" => "USA",
                "EU" | "EUR" => "Europe",
                "JP" | "JPN" => "Japan",
                "WOR" => "World",
                "United Kingdom" => "UK",
                "Czech" | "Czech Republic" => "Czechia",
                "KR" | "KOR" => "Korea",
                _ => return None,
            })
        })
        .collect()
}

/// GoodTools region letters and Sega's digits.
pub fn letter_regions(inner: &str) -> Option<Vec<&'static str>> {
    let one = |code: &str| {
        Some(match code {
            "A" => "Australia",
            "B" => "Brazil",
            "C" => "China",
            "E" | "8" => "Europe",
            "F" => "France",
            "G" => "Germany",
            "H" | "NL" => "Netherlands",
            "I" => "Italy",
            "J" | "1" => "Japan",
            "K" => "Korea",
            "R" => "Russia",
            "S" => "Spain",
            "Sw" => "Sweden",
            "U" | "4" | "5" => "USA",
            "W" => "World",
            "Unk" => "Unknown",
            _ => return None,
        })
    };
    if let Some(region) = one(inner) {
        return Some(vec![region]);
    }
    // Only the combinations of the big three occur, such as `JUE`.
    let combined = inner.len() > 1 && inner.chars().all(|c| "JUEW".contains(c));
    if !combined {
        return None;
    }
    inner.chars().map(|c| one(&c.to_string())).collect()
}

pub fn translation_language(code: &str) -> Option<&'static str> {
    Some(match code.to_ascii_lowercase().as_str() {
        "eng" | "en" => "En",
        "fre" | "fr" => "Fr",
        "ger" | "de" => "De",
        "spa" | "es" => "Es",
        "ita" | "it" => "It",
        "por" | "pt" => "Pt",
        "dut" | "nl" => "Nl",
        "swe" | "sv" => "Sv",
        "nor" | "no" => "No",
        "dan" | "da" => "Da",
        "fin" | "fi" => "Fi",
        "pol" | "pl" => "Pl",
        "rus" | "ru" => "Ru",
        "jap" | "jpn" | "ja" => "Ja",
        "chi" | "zh" => "Zh",
        "kor" | "ko" => "Ko",
        _ => return None,
    })
}

pub fn usual_language(region: &str) -> Option<&'static str> {
    Some(match region {
        "USA" | "UK" | "Australia" | "New Zealand" | "Ireland" => "En",
        "Japan" => "Ja",
        "France" => "Fr",
        "Germany" | "Austria" => "De",
        "Spain" | "Mexico" | "Argentina" => "Es",
        "Italy" => "It",
        "Netherlands" => "Nl",
        "Sweden" => "Sv",
        "Norway" => "No",
        "Denmark" => "Da",
        "Finland" => "Fi",
        "Poland" => "Pl",
        "Russia" => "Ru",
        "Portugal" => "Pt",
        "Brazil" => "Pt-BR",
        "Greece" => "El",
        "Korea" => "Ko",
        "China" | "Taiwan" | "Hong Kong" => "Zh",
        _ => return None,
    })
}

pub fn country(code: &str) -> Option<&'static str> {
    const CODES: [(&str, &str); 33] = [
        ("US", "USA"),
        ("JP", "Japan"),
        ("GB", "UK"),
        ("EU", "Europe"),
        ("AS", "Asia"),
        ("DE", "Germany"),
        ("FR", "France"),
        ("ES", "Spain"),
        ("IT", "Italy"),
        ("NL", "Netherlands"),
        ("SE", "Sweden"),
        ("AU", "Australia"),
        ("BR", "Brazil"),
        ("KR", "Korea"),
        ("CN", "China"),
        ("CA", "Canada"),
        ("PL", "Poland"),
        ("RU", "Russia"),
        ("DK", "Denmark"),
        ("FI", "Finland"),
        ("NO", "Norway"),
        ("CH", "Switzerland"),
        ("BE", "Belgium"),
        ("AT", "Austria"),
        ("PT", "Portugal"),
        ("GR", "Greece"),
        ("CZ", "Czechia"),
        ("IE", "Ireland"),
        ("NZ", "New Zealand"),
        ("MX", "Mexico"),
        ("AR", "Argentina"),
        ("TW", "Taiwan"),
        ("HK", "Hong Kong"),
    ];
    CODES.iter().find(|c| c.0 == code).map(|c| c.1)
}

const REGIONS: [&str; 41] = [
    "USA",
    "Europe",
    "Japan",
    "World",
    "Asia",
    "Australia",
    "Brazil",
    "Canada",
    "China",
    "France",
    "Germany",
    "Hong Kong",
    "Italy",
    "Korea",
    "Netherlands",
    "Spain",
    "Sweden",
    "Taiwan",
    "UK",
    "Russia",
    "Export",
    "Scandinavia",
    "Latin America",
    "South Africa",
    "New Zealand",
    "Singapore",
    "Ireland",
    "Switzerland",
    "Ukraine",
    "Austria",
    "Belgium",
    "Denmark",
    "Finland",
    "Greece",
    "Norway",
    "Poland",
    "Portugal",
    "Argentina",
    "Mexico",
    "Israel",
    "Czechia",
];

/// No-Intro's codes.
pub const LANGUAGES: [&str; 68] = [
    "En", "En-US", "En-GB", "Ja", "Fr", "Fr-FR", "Fr-CA", "De", "Es", "Es-ES", "Es-XL", "Es-MX",
    "It", "Nl", "Pt", "Pt-PT", "Pt-BR", "Sv", "No", "Da", "Fi", "Zh", "Zh-Hant", "Zh-Hans", "Ko",
    "Pl", "Ru", "El", "Tr", "Cs", "Hu", "Ca", "Th", "Hr", "Hi", "Ar", "He", "Is", "Sl", "Ro", "Bg",
    "Uk", "Gd", "Sr", "Id", "Gl", "Vi", "Eo", "Sk", "Kw", "Nb", "Nn", "Eu", "Uz", "Fa", "Lt", "Tl",
    "Ms", "Af", "Et", "Lv", "Ga", "Cy", "Sq", "Mk", "Ka", "Bn", "Ta",
];
