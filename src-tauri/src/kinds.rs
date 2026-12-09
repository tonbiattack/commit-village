//! Building kinds: a small, explainable classification of repositories.
//!
//! The kind only changes the look of a house, never its level or rewards, so a
//! wrong guess is harmless and the user can always override it. Classification
//! is deliberately rule-based (no network, no model): the language plus a few
//! keywords in the repository name cover the common cases, and everything else
//! falls back to a plain home.

pub const KINDS: &[(&str, &str)] = &[
    ("home", "住宅"),
    ("workshop", "工房"),
    ("shop", "商店"),
    ("arcade", "遊技場"),
];

pub fn valid(kind: &str) -> bool {
    KINDS.iter().any(|(id, _)| *id == kind)
}

/// Guesses the kind from what we already store about a repository.
pub fn classify(language: Option<&str>, name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let has = |needle: &str| name.contains(needle);

    if [
        "game", "unity", "godot", "rogue", "puzzle", "play", "arcade",
    ]
    .iter()
    .any(|needle| has(needle))
    {
        return "arcade";
    }
    if [
        "cli", "tool", "compiler", "parser", "kernel", "firmware", "engine", "sdk",
    ]
    .iter()
    .any(|needle| has(needle))
    {
        return "workshop";
    }
    if ["web", "site", "portfolio", "blog", "shop", "store", "ui"]
        .iter()
        .any(|needle| has(needle))
    {
        return "shop";
    }

    match language.unwrap_or_default() {
        "Rust" | "C" | "C++" | "Go" | "Zig" | "Assembly" | "Makefile" => "workshop",
        "TypeScript" | "JavaScript" | "Vue" | "Svelte" | "HTML" | "CSS" | "SCSS" | "PHP"
        | "Ruby" => "shop",
        "Lua" | "GDScript" => "arcade",
        _ => "home",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keywords_win_over_language() {
        assert_eq!(classify(Some("Rust"), "my-game"), "arcade");
        assert_eq!(classify(Some("TypeScript"), "tiny-compiler"), "workshop");
        assert_eq!(classify(Some("Rust"), "portfolio-site"), "shop");
    }

    #[test]
    fn language_decides_when_the_name_is_neutral() {
        assert_eq!(classify(Some("Rust"), "commit-village"), "workshop");
        assert_eq!(classify(Some("TypeScript"), "commit-village"), "shop");
        assert_eq!(classify(Some("Lua"), "commit-village"), "arcade");
        assert_eq!(classify(Some("Python"), "commit-village"), "home");
        assert_eq!(classify(None, "commit-village"), "home");
    }

    #[test]
    fn every_kind_is_valid_and_labeled() {
        for (id, label) in KINDS {
            assert!(valid(id));
            assert!(!label.is_empty());
        }
        assert!(!valid("castle"));
    }
}
