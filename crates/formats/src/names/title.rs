//! Titles: articles, versions and the key that matching compares.

use unicode_normalization::UnicodeNormalization;

/// Articles that No-Intro and others move behind the main title.
const ARTICLES: [&str; 22] = [
    "The", "A", "An", "Le", "La", "Les", "L'", "Der", "Die", "Das", "Ein", "Eine", "El", "Los",
    "Las", "Il", "Lo", "Gli", "De", "Het", "Un", "Une",
];

/// `Sleeping Robot, The - A New Dawn` becomes `The Sleeping Robot - A New Dawn`.
/// The article of a subtitle stays where it is.
pub fn display(title: &str) -> String {
    let (main, subtitle) = match title.find(" - ") {
        Some(at) => title.split_at(at),
        None => (title, ""),
    };
    let moved = main.rsplit_once(", ").and_then(|(rest, article)| {
        let known = ARTICLES.iter().any(|a| a.eq_ignore_ascii_case(article));
        let space = if article.ends_with('\'') { "" } else { " " };
        known.then(|| format!("{article}{space}{rest}{subtitle}"))
    });
    moved.unwrap_or_else(|| title.to_string())
}

/// The No-Intro form, with a leading English article behind the main title.
/// Other languages' articles are also English words (`Die`), so they stay.
pub fn sort(title: &str) -> String {
    if display(title) != title {
        return title.to_string();
    }
    let (main, subtitle) = match title.find(" - ") {
        Some(at) => title.split_at(at),
        None => (title, ""),
    };
    let moved = main.split_once(' ').and_then(|(article, rest)| {
        ["The", "A", "An"].contains(&article).then(|| format!("{rest}, {article}{subtitle}"))
    });
    moved.unwrap_or_else(|| title.to_string())
}

/// `v1.2`, `V1.1`.
pub fn is_version(text: &str) -> bool {
    text.strip_prefix(['v', 'V']).is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_digit())
            && rest.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
    })
}

/// Splits `Pixel Miner v1.2` or `Pixel Miner Rev B`.
pub fn split_version(title: &str) -> Option<(&str, &str)> {
    let (rest, last) = title.rsplit_once(' ')?;
    if is_version(last) {
        return Some((rest.trim_end(), last));
    }
    let start = rest.strip_suffix(" Rev")?.len();
    (last.len() <= 2).then(|| (&title[..start], &title[start + 1..]))
}

/// `03 - Star Hopper` gives `Star Hopper`. `1942 Squadron` is all title.
pub fn without_number(title: &str) -> Option<&str> {
    let digits = title.len() - title.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if !(1..=3).contains(&digits) {
        return None;
    }
    let rest = title[digits..].trim_start();
    let rest = rest.strip_prefix("- ").or_else(|| rest.strip_prefix(". "))?;
    (!rest.trim().is_empty()).then(|| rest.trim())
}

/// `StarHopper` gives `Star Hopper`.
pub fn split_at_capitals(text: &str) -> String {
    let mut spaced = String::new();
    let mut lower_before = false;
    for c in text.chars() {
        if lower_before && c.is_uppercase() {
            spaced.push(' ');
        }
        lower_before = c.is_lowercase();
        spaced.push(c);
    }
    spaced
}

/// The key that titles are matched by, together with the system. It ignores
/// case, accents, punctuation, articles and whether a name is stored composed
/// or decomposed (macOS). Letters of every script stay.
pub fn title_key(title: &str) -> String {
    let folded: String = display(title)
        .nfkd()
        // Only the Latin accents: Japanese voicing marks change the word.
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .flat_map(char::to_lowercase)
        .collect();
    let spaced = folded.replace('&', " and ").replace("l'", "l' ");
    let mut words: Vec<&str> = spaced.split_whitespace().collect();
    let is_article = |w: &str| ARTICLES.iter().any(|a| a.eq_ignore_ascii_case(w));
    if words.len() > 1 && is_article(words[0]) {
        words.remove(0);
    }
    words
        .concat()
        .chars()
        .filter(|c| c.is_alphanumeric() || ('\u{3099}'..='\u{309a}').contains(c))
        .collect()
}
