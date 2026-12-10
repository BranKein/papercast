// slot: pc-xmi.7 이후 화면이 사용
#![allow(dead_code)]

use gpui::{Div, ElementId, FontWeight, IntoElement, Rgba, Role, Stateful, div, prelude::*};
use papercast_service::cli::Stage;

use crate::theme::{Colors, FONT_UI, FS_LG, FS_SM, FS_XL, R_MD, R_SM, SP_1, SP_2, SP_5};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageStatus {
    Todo,
    Running,
    Done,
    Imported,
    ImportedSkipped,
    Blocked,
    Failed,
    Skip,
}

impl StageStatus {
    pub fn from_import(stage: &Stage) -> Option<Self> {
        stage.imported.then_some(if stage.skipped {
            Self::ImportedSkipped
        } else {
            Self::Imported
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Todo => "대기",
            Self::Running => "진행 중",
            Self::Done => "완료",
            Self::Imported => "완료 · 가져옴",
            Self::ImportedSkipped => "건너뜀 · 가져옴",
            Self::Blocked => "기다림",
            Self::Failed => "실패",
            Self::Skip => "생략",
        }
    }

    pub fn color(self, c: &Colors) -> Rgba {
        match self {
            Self::Todo | Self::Skip | Self::ImportedSkipped => c.off,
            Self::Running => c.running,
            Self::Done | Self::Imported => c.done,
            Self::Blocked => c.wait,
            Self::Failed => c.fail,
        }
    }

    // shortcut: Unicode icons depend on font coverage; replace with paths when screens integrate.
    fn glyph(self) -> &'static str {
        match self {
            Self::Todo => "○",
            Self::Running => "◐",
            Self::Done | Self::Imported => "●",
            Self::Blocked => "⌛\u{fe0e}",
            Self::Failed => "✕",
            Self::Skip | Self::ImportedSkipped => "–",
        }
    }
}

pub fn step_dots_label(stages: &[(&'static str, StageStatus)]) -> String {
    stages
        .iter()
        .filter(|(_, status)| *status != StageStatus::Skip)
        .map(|(name, status)| format!("{name} {}", status.label()))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn step_dots(stages: &[(&'static str, StageStatus)], colors: &Colors) -> impl IntoElement {
    let label = step_dots_label(stages);
    div()
        .id(gpui::SharedString::from(label.clone()))
        .role(Role::Image)
        .aria_label(label)
        .flex()
        .items_center()
        .gap(SP_2)
        .font_family(FONT_UI)
        .children(
            stages
                .iter()
                .filter(|(_, status)| *status != StageStatus::Skip)
                .map(|(_, status)| stage_dot(*status, colors)),
        )
}

pub fn stage_dot(status: StageStatus, colors: &Colors) -> Div {
    div()
        .flex_none()
        .size(FS_XL)
        .flex()
        .items_center()
        .justify_center()
        .text_size(FS_XL)
        .line_height(FS_XL)
        .text_color(status.color(colors))
        .child(status.glyph())
}

pub fn audio_progress_text(pct: Option<u8>) -> String {
    pct.map_or_else(|| "준비 중".into(), |pct| format!("{pct}%"))
}

pub fn status_chip(label: &str, status: StageStatus, colors: &Colors) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(SP_1)
        .py(SP_1 / 2.0)
        .px(SP_2)
        .rounded(R_SM)
        .bg(colors.rail)
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(FS_SM)
        .text_color(colors.text)
        .child(
            div()
                .size(FS_LG)
                .flex()
                .items_center()
                .justify_center()
                .text_color(status.color(colors))
                .child(status.glyph()),
        )
        .child(label.to_owned())
}

#[derive(Clone, Copy, Debug)]
pub enum ButtonKind {
    Primary,
    Secondary,
    Danger,
}

/// Callers can attach `.on_click(...)`; disabled buttons suppress activation.
pub fn button(
    id: impl Into<ElementId>,
    label: &str,
    kind: ButtonKind,
    disabled: bool,
    colors: &Colors,
) -> Stateful<Div> {
    let (bg, text, border) = match (kind, disabled) {
        (_, true) => (colors.rail, colors.text_2, colors.off),
        (ButtonKind::Primary, false) => (colors.accent, colors.accent_ink, colors.accent),
        (ButtonKind::Secondary, false) => (colors.bg, colors.text, colors.off),
        (ButtonKind::Danger, false) => (colors.bg, colors.fail_text, colors.off),
    };
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .h(SP_5 + R_MD)
        .px(SP_2)
        .rounded(R_MD)
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_color(text)
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(FS_SM)
        .child(label.to_owned())
        .when(disabled, |el| {
            el.cursor_default()
                .aria_description("사용할 수 없음")
                .capture_any_mouse_down(|_, _, cx| cx.stop_propagation())
                .capture_any_mouse_up(|_, _, cx| cx.stop_propagation())
                .capture_key_up(|_, window, _| window.prevent_default())
        })
        .when(!disabled, |el| {
            el.cursor_pointer()
                .tab_index(0)
                .focus_visible(|style| style.border_color(colors.accent))
        })
}

pub fn order_badge(order: u32, colors: &Colors) -> impl IntoElement {
    div()
        .id(("order-badge", order as usize))
        .role(Role::Label)
        .aria_label(format!("대기열 순서 {order}"))
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .min_w(SP_5)
        .min_h(SP_5)
        .px(SP_1)
        .rounded(R_SM)
        .bg(colors.rail)
        .text_color(colors.text)
        .font_family(FONT_UI)
        .font_weight(FontWeight::MEDIUM)
        .text_size(FS_SM)
        .child(order.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{Palette, Scheme};

    #[test]
    fn status_labels() {
        for (status, label) in [
            (StageStatus::Todo, "대기"),
            (StageStatus::Running, "진행 중"),
            (StageStatus::Done, "완료"),
            (StageStatus::Imported, "완료 · 가져옴"),
            (StageStatus::ImportedSkipped, "건너뜀 · 가져옴"),
            (StageStatus::Blocked, "기다림"),
            (StageStatus::Failed, "실패"),
            (StageStatus::Skip, "생략"),
        ] {
            assert_eq!(status.label(), label);
        }
    }

    #[test]
    fn dots_label_omits_skipped_stages() {
        assert_eq!(
            step_dots_label(&[
                ("PDF", StageStatus::Done),
                ("리뷰", StageStatus::Running),
                ("대본", StageStatus::Skip),
                ("오디오", StageStatus::Skip),
            ]),
            "PDF 완료, 리뷰 진행 중"
        );
        assert_eq!(step_dots_label(&[]), "");
        assert_eq!(step_dots_label(&[("오디오", StageStatus::Skip)]), "");
    }

    #[test]
    fn status_colors_follow_every_theme() {
        for palette in [Palette::Ink, Palette::Metro, Palette::Celadon] {
            for scheme in [Scheme::Light, Scheme::Dark] {
                let c = Colors::of(palette, scheme);
                for (status, color) in [
                    (StageStatus::Todo, c.off),
                    (StageStatus::Running, c.running),
                    (StageStatus::Done, c.done),
                    (StageStatus::Imported, c.done),
                    (StageStatus::ImportedSkipped, c.off),
                    (StageStatus::Blocked, c.wait),
                    (StageStatus::Failed, c.fail),
                    (StageStatus::Skip, c.off),
                ] {
                    assert_eq!(status.color(c), color);
                }
            }
        }
    }
}
