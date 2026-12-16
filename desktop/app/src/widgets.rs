// slot: pc-xmi.7 이후 화면이 사용
#![allow(dead_code)]

use gpui::{Div, ElementId, FontWeight, IntoElement, Rgba, Role, Stateful, div, prelude::*, px};
use papercast_service::cli::Stage;

use crate::theme::{Colors, FONT_UI, FS_LG, FS_SM, FS_XL, FS_XS, R_MD, R_SM, SP_1, SP_2, SP_5};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageStatus {
    Todo,
    Running,
    Done,
    Imported,
    ImportedSkipped,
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
            Self::Failed => "실패",
            Self::Skip => "생략",
        }
    }

    pub fn color(self, c: &Colors) -> Rgba {
        match self {
            Self::Todo | Self::Skip | Self::ImportedSkipped => c.off,
            Self::Running => c.running,
            Self::Done | Self::Imported => c.done,
            Self::Failed => c.fail,
        }
    }

    // shortcut: Unicode icons depend on font coverage; replace with paths when screens integrate.
    fn glyph(self) -> &'static str {
        match self {
            Self::Todo => "○",
            Self::Running => "◐",
            Self::Done | Self::Imported => "●",
            Self::Failed => "✕",
            Self::Skip | Self::ImportedSkipped => "–",
        }
    }
}

fn visible_stages(
    stages: &[(&'static str, StageStatus)],
) -> impl Iterator<Item = (&'static str, StageStatus)> {
    stages.iter().copied().filter(|(name, status)| {
        *status != StageStatus::Skip
            && (*name != "PDF" || matches!(status, StageStatus::Running | StageStatus::Failed))
    })
}

fn stage_flow_label(stages: &[(&'static str, StageStatus)]) -> String {
    stages
        .iter()
        .map(|(name, status)| format!("{name} {}", status.label()))
        .collect::<Vec<_>>()
        .join(", ")
}

fn stage_badge_text(name: &str, status: StageStatus) -> String {
    match status {
        StageStatus::Done | StageStatus::Imported => format!("✓ {name}"),
        StageStatus::Running => match name {
            "PDF" => "PDF 받는 중".into(),
            "리뷰" => "리뷰 중".into(),
            _ => format!("{name} 생성 중"),
        },
        StageStatus::Failed => format!("{name} 실패"),
        _ => name.into(),
    }
}

pub fn stage_flow(
    stages: &[(&'static str, StageStatus)],
    colors: &Colors,
) -> Option<Stateful<Div>> {
    let visible = visible_stages(stages).collect::<Vec<_>>();
    if visible.is_empty() {
        return None;
    }
    let label = stage_flow_label(&visible);
    Some(
        div()
            .id(gpui::SharedString::from(label.clone()))
            .role(Role::Image)
            .aria_label(label)
            .flex()
            .flex_none()
            .items_center()
            .font_family(FONT_UI)
            .children(visible.iter().enumerate().map(|(index, &(name, status))| {
                let (ink, border, fill) = match status {
                    StageStatus::Done | StageStatus::Imported => (
                        colors.done,
                        colors.line.blend(colors.done.opacity(0.45)),
                        colors.bg.blend(colors.done.opacity(0.09)),
                    ),
                    StageStatus::Running => (
                        colors.running,
                        colors.running,
                        colors.bg.blend(colors.running.opacity(0.10)),
                    ),
                    StageStatus::Failed => (
                        colors.fail_text,
                        colors.fail,
                        colors.bg.blend(colors.fail.opacity(0.09)),
                    ),
                    StageStatus::ImportedSkipped => (colors.off, colors.line, colors.bg),
                    _ => (colors.text_2, colors.line, colors.bg),
                };
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .h(px(22.0))
                    .px(SP_2)
                    .gap(R_MD)
                    .border_1()
                    .border_color(border)
                    .bg(fill)
                    .text_size(FS_XS)
                    .line_height(px(18.0))
                    .text_color(ink)
                    .when(index == 0, |badge| {
                        badge.rounded_tl(px(30.0)).rounded_bl(px(30.0))
                    })
                    .when(index + 1 == visible.len(), |badge| {
                        badge.rounded_tr(px(30.0)).rounded_br(px(30.0))
                    })
                    .when(index != 0, |badge| {
                        badge
                            .ml(px(-1.0))
                            .child(div().text_color(colors.text_2).child("›"))
                    })
                    .when(status == StageStatus::Todo, |badge| {
                        badge.border_dashed().opacity(0.75)
                    })
                    .when(status == StageStatus::Running, |badge| {
                        badge.font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(stage_badge_text(name, status))
            })),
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
            (StageStatus::Failed, "실패"),
            (StageStatus::Skip, "생략"),
        ] {
            assert_eq!(status.label(), label);
        }
    }

    #[test]
    fn flow_omits_skips_and_shows_pdf_only_when_running_or_failed() {
        use StageStatus::*;

        for (pdf, expected) in [
            (Todo, "리뷰 완료, 대본 진행 중"),
            (Done, "리뷰 완료, 대본 진행 중"),
            (Imported, "리뷰 완료, 대본 진행 중"),
            (ImportedSkipped, "리뷰 완료, 대본 진행 중"),
            (Skip, "리뷰 완료, 대본 진행 중"),
            (Running, "PDF 진행 중, 리뷰 완료, 대본 진행 중"),
            (Failed, "PDF 실패, 리뷰 완료, 대본 진행 중"),
        ] {
            let visible = visible_stages(&[
                ("PDF", pdf),
                ("리뷰", Done),
                ("대본", Running),
                ("오디오", Skip),
            ])
            .collect::<Vec<_>>();
            assert_eq!(stage_flow_label(&visible), expected);
        }
        let colors = Colors::of(Palette::Ink, Scheme::Light);
        assert!(stage_flow(&[("PDF", Done), ("오디오", Skip)], &colors).is_none());
    }

    #[test]
    fn flow_badges_use_stage_specific_running_copy() {
        for (name, expected) in [
            ("PDF", "PDF 받는 중"),
            ("리뷰", "리뷰 중"),
            ("대본", "대본 생성 중"),
            ("오디오", "오디오 생성 중"),
        ] {
            assert_eq!(stage_badge_text(name, StageStatus::Running), expected);
        }
        assert_eq!(stage_badge_text("리뷰", StageStatus::Failed), "리뷰 실패");
    }

    #[test]
    fn flow_keeps_imported_stages_and_their_accessible_statuses() {
        use StageStatus::*;

        let visible = visible_stages(&[
            ("리뷰", Imported),
            ("대본", ImportedSkipped),
            ("오디오", Todo),
        ])
        .collect::<Vec<_>>();
        assert_eq!(
            stage_flow_label(&visible),
            "리뷰 완료 · 가져옴, 대본 건너뜀 · 가져옴, 오디오 대기"
        );
        assert_eq!(stage_badge_text("리뷰", Imported), "✓ 리뷰");
        assert_eq!(stage_badge_text("대본", ImportedSkipped), "대본");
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
                    (StageStatus::Failed, c.fail),
                    (StageStatus::Skip, c.off),
                ] {
                    assert_eq!(status.color(c), color);
                }
            }
        }
    }
}
