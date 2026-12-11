//! Workspace icons. Either a built-in name, which becomes a one-color symbol
//! drawn in the workspace's color, or any short custom text: letters such as
//! `AP` (also drawn in the color) or an emoji (which keeps its own colors).

/// Built-in icons: name and symbol. All are text symbols, not emoji, so the
/// terminal draws them in the workspace's color.
pub const BUILT_IN: &[(&str, &str)] = &[
    ("dot", "●"),
    ("square", "■"),
    ("diamond", "◆"),
    ("triangle", "▲"),
    ("star", "★"),
    ("heart", "♥"),
    ("flag", "⚑"),
    ("home", "⌂"),
    ("gear", "⚙"),
    ("pencil", "✎"),
    ("cloud", "☁"),
    ("check", "✔"),
    ("plus", "✚"),
    ("music", "♪"),
    ("flask", "⚗"),
    ("tools", "⚒"),
    ("mail", "✉"),
    ("menu", "☰"),
    ("helm", "⎈"),
    ("atom", "⚛"),
    ("plane", "✈"),
    ("clover", "☘"),
    ("crown", "♛"),
    ("lambda", "λ"),
    ("sigma", "Σ"),
    ("infinity", "∞"),
    ("command", "⌘"),
    ("code", "</>"),
    ("term", ">_"),
];

/// The symbol to show: a built-in name becomes its symbol, anything else is
/// shown as typed.
pub fn resolve(icon: &str) -> &str {
    BUILT_IN
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(icon))
        .map_or(icon, |(_, symbol)| symbol)
}

pub fn names() -> String {
    BUILT_IN
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_names_resolve_case_insensitively() {
        assert_eq!(resolve("star"), "★");
        assert_eq!(resolve("Code"), "</>");
    }

    #[test]
    fn custom_text_is_kept() {
        assert_eq!(resolve("AP"), "AP");
        assert_eq!(resolve("🚀"), "🚀");
    }

    #[test]
    fn built_ins_are_unique_and_fit_the_icon_limit() {
        let mut names: Vec<_> = BUILT_IN.iter().map(|(name, _)| *name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), BUILT_IN.len());
        for (_, symbol) in BUILT_IN {
            assert!(symbol.chars().count() <= crate::config::MAX_ICON_CHARS);
        }
    }
}
