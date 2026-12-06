//! Shell dimensions and the narrow-window rules from `docs/design/ia.md`.
use gpui::{Pixels, px};

pub const TOP_BAR_H: Pixels = px(48.0);
pub const RAIL_WIDE_W: Pixels = px(160.0);
pub const RAIL_ICON_W: Pixels = px(48.0);
pub const QUEUE_W: Pixels = px(320.0);
pub const QUEUE_EDGE_W: Pixels = px(24.0);
pub const MINI_PLAYER_H: Pixels = px(56.0);

/// Below this width the queue folds into an edge tab.
pub const QUEUE_DOCK_MIN_W: f32 = 1100.0;
/// Below this width the rail shows icons only.
pub const RAIL_WIDE_MIN_W: f32 = 800.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailMode {
    Wide,
    Icons,
}

impl RailMode {
    pub fn toggled(self) -> Self {
        match self {
            Self::Wide => Self::Icons,
            Self::Icons => Self::Wide,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueueMode {
    /// Always visible, beside the main area.
    Docked,
    /// Folded to a thin tab at the right edge.
    Edge,
    /// Opened from the edge tab, over the main area.
    Overlay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub rail: RailMode,
    pub queue: QueueMode,
}

impl Layout {
    /// `rail_override` is the user's manual choice and beats the width rule;
    /// `queue_open` only matters while the queue is not docked.
    pub fn for_width(width: f32, rail_override: Option<RailMode>, queue_open: bool) -> Self {
        let rail = rail_override.unwrap_or(if width < RAIL_WIDE_MIN_W {
            RailMode::Icons
        } else {
            RailMode::Wide
        });
        let queue = if width >= QUEUE_DOCK_MIN_W {
            QueueMode::Docked
        } else if queue_open {
            QueueMode::Overlay
        } else {
            QueueMode::Edge
        };
        Self { rail, queue }
    }

    pub fn rail_width(self) -> Pixels {
        match self.rail {
            RailMode::Wide => RAIL_WIDE_W,
            RailMode::Icons => RAIL_ICON_W,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_docks_from_1100() {
        assert_eq!(
            Layout::for_width(1100.0, None, false).queue,
            QueueMode::Docked
        );
        assert_eq!(
            Layout::for_width(1099.0, None, false).queue,
            QueueMode::Edge
        );
        assert_eq!(
            Layout::for_width(1099.0, None, true).queue,
            QueueMode::Overlay
        );
        assert_eq!(
            Layout::for_width(1400.0, None, true).queue,
            QueueMode::Docked
        );
    }

    #[test]
    fn rail_collapses_below_800() {
        assert_eq!(Layout::for_width(800.0, None, false).rail, RailMode::Wide);
        assert_eq!(Layout::for_width(799.0, None, false).rail, RailMode::Icons);
        assert_eq!(Layout::for_width(700.0, None, false).rail, RailMode::Icons);
    }

    #[test]
    fn manual_rail_choice_wins() {
        let narrow = Layout::for_width(700.0, Some(RailMode::Wide), false);
        assert_eq!(narrow.rail, RailMode::Wide);
        let wide = Layout::for_width(1400.0, Some(RailMode::Icons), false);
        assert_eq!(wide.rail, RailMode::Icons);
        assert_eq!(wide.rail_width(), RAIL_ICON_W);
    }
}
