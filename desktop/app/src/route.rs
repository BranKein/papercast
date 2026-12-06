//! What the main area (C) shows. Detail screens add variants here.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    #[default]
    Recommendations,
    Library,
    Prompts,
    Settings,
}

impl Route {
    /// Rail order; ⌘1~4 follow it.
    pub const RAIL: [Route; 4] = [
        Route::Recommendations,
        Route::Library,
        Route::Prompts,
        Route::Settings,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Recommendations => "추천",
            Self::Library => "라이브러리",
            Self::Prompts => "프롬프트",
            Self::Settings => "설정",
        }
    }

    // shortcut: Unicode glyphs depend on font coverage; replace with paths when icons land.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::Recommendations => "⌂",
            Self::Library => "▤",
            Self::Prompts => "✎",
            Self::Settings => "⚙\u{fe0e}",
        }
    }

    /// The ⌘ number of this rail item (1-based).
    pub fn shortcut_index(self) -> usize {
        Self::RAIL
            .iter()
            .position(|r| *r == self)
            .map_or(0, |i| i + 1)
    }

    pub fn from_shortcut_index(index: usize) -> Option<Route> {
        index
            .checked_sub(1)
            .and_then(|i| Self::RAIL.get(i))
            .copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_1_to_4_map_to_rail_order() {
        let mapped: Vec<_> = (1..=4).map(Route::from_shortcut_index).collect();
        assert_eq!(
            mapped,
            [
                Some(Route::Recommendations),
                Some(Route::Library),
                Some(Route::Prompts),
                Some(Route::Settings)
            ]
        );
        assert_eq!(Route::from_shortcut_index(0), None);
        assert_eq!(Route::from_shortcut_index(5), None);
    }

    #[test]
    fn shortcut_index_round_trips() {
        for route in Route::RAIL {
            assert_eq!(
                Route::from_shortcut_index(route.shortcut_index()),
                Some(route)
            );
        }
    }
}
