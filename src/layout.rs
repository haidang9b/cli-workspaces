//! Pane layouts a workspace can save. The desktop window opens a workspace
//! that has one as a single tab split into these panes, each starting the
//! program the user saved for it. Panes are counted left to right, then top
//! to bottom.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// How a workspace's tab is split. The id (`single`, `main-side`, ...) is what
/// config.toml, the CLI and the desktop window use.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize, clap::ValueEnum,
)]
#[serde(rename_all = "kebab-case")]
#[value(rename_all = "kebab-case")]
pub enum Layout {
    /// One pane.
    #[default]
    Single,
    /// Two panes side by side.
    Columns,
    /// Two panes, one above the other.
    Rows,
    /// One big pane on the left, two stacked on the right.
    MainSide,
    /// Two by two.
    Grid,
}

#[derive(Debug, thiserror::Error, PartialEq)]
#[error("unknown layout {0:?}; use one of: single, columns, rows, main-side, grid")]
pub struct UnknownLayout(pub String);

impl Layout {
    /// Every layout, in the order they're offered.
    pub const ALL: [Layout; 5] = [
        Layout::Single,
        Layout::Columns,
        Layout::Rows,
        Layout::MainSide,
        Layout::Grid,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Layout::Single => "single",
            Layout::Columns => "columns",
            Layout::Rows => "rows",
            Layout::MainSide => "main-side",
            Layout::Grid => "grid",
        }
    }

    /// What people see, e.g. "2 side by side".
    pub fn name(self) -> &'static str {
        match self {
            Layout::Single => "1 pane",
            Layout::Columns => "2 side by side",
            Layout::Rows => "2 stacked",
            Layout::MainSide => "3: 1 big + 2",
            Layout::Grid => "4: 2 × 2",
        }
    }

    pub fn pane_count(self) -> usize {
        match self {
            Layout::Single => 1,
            Layout::Columns | Layout::Rows => 2,
            Layout::MainSide => 3,
            Layout::Grid => 4,
        }
    }
}

impl FromStr for Layout {
    type Err = UnknownLayout;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Layout::ALL
            .into_iter()
            .find(|layout| layout.id() == text)
            .ok_or_else(|| UnknownLayout(text.to_owned()))
    }
}

impl fmt::Display for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.id())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_parse_back_and_match_serde_and_clap() {
        use clap::ValueEnum;
        for layout in Layout::ALL {
            assert_eq!(layout.id().parse::<Layout>(), Ok(layout));
            assert_eq!(layout.to_string(), layout.id());
            assert_eq!(
                serde_json::to_value(layout).unwrap(),
                serde_json::json!(layout.id())
            );
            let back: Layout = serde_json::from_value(serde_json::json!(layout.id())).unwrap();
            assert_eq!(back, layout);
            let possible = layout.to_possible_value().unwrap();
            assert_eq!(possible.get_name(), layout.id());
        }
        assert_eq!(Layout::value_variants(), Layout::ALL.as_slice());
    }

    #[test]
    fn pane_counts_and_names() {
        let counts: Vec<usize> = Layout::ALL.iter().map(|l| l.pane_count()).collect();
        assert_eq!(counts, [1, 2, 2, 3, 4]);
        assert_eq!(Layout::default(), Layout::Single);
        assert_eq!(Layout::MainSide.name(), "3: 1 big + 2");
    }

    #[test]
    fn unknown_ids_list_the_valid_ones() {
        let err = "mainside".parse::<Layout>().unwrap_err().to_string();
        assert!(err.contains("\"mainside\""), "{err}");
        assert!(err.contains("main-side") && err.contains("grid"), "{err}");
        assert!("Grid".parse::<Layout>().is_err());
        assert!("".parse::<Layout>().is_err());
    }
}
