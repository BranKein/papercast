//! D8 프롬프트: kinds on the left, a read-only monospace body, version history.
//! Sample data only; save, revert and pin stay disabled until a real store exists.
use std::ops::Range;

use gpui::{
    Context, FontWeight, HighlightStyle, InteractiveElement, IntoElement, ParentElement, Render,
    Role, StatefulInteractiveElement, Styled, StyledText, Window, div, prelude::*,
};

use super::{
    recommendations::sample_badge,
    samples::{PromptKind, PromptSource, PromptVersion},
};
use crate::{
    theme::{
        Colors, FONT_MONO, FONT_UI, FS_2XL, FS_LG, FS_MD, FS_SM, FS_XS, R_MD, R_SM, SP_1, SP_2,
        SP_3, SP_4, SP_5, Theme,
    },
    widgets::{ButtonKind, button},
};

/// Below this window width the kind list and the body stack vertically.
const STACK_W: f32 = 800.0;

pub struct PromptsView {
    source: Box<dyn PromptSource>,
    kinds: Vec<PromptKind>,
    selected: usize,
    versions: Vec<PromptVersion>,
    /// Version shown in the body; `None` means the kind's current version.
    viewing: Option<u32>,
}

impl PromptsView {
    pub fn new(source: Box<dyn PromptSource>) -> Self {
        let kinds = source.kinds();
        let versions = kinds
            .first()
            .map(|k| source.versions(&k.id))
            .unwrap_or_default();
        Self {
            source,
            kinds,
            selected: 0,
            versions,
            viewing: None,
        }
    }

    fn select(&mut self, index: usize) {
        self.selected = index;
        self.viewing = None;
        self.versions = self.source.versions(&self.kinds[index].id);
    }

    fn kind_list(&self, c: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .gap(SP_1)
            .children(self.kinds.iter().enumerate().map(|(i, kind)| {
                let active = i == self.selected;
                div()
                    .id(("prompt-kind", i))
                    .role(Role::Button)
                    .aria_label(format!("{}, 현재 버전 {}", kind.name, kind.current_version))
                    .aria_selected(active)
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .px(SP_3)
                    .py(SP_2)
                    .rounded(R_MD)
                    .border_1()
                    .border_color(if active { c.accent } else { c.line })
                    .when(active, |row| row.bg(c.selection))
                    .hover(|style| style.border_color(c.accent))
                    .focus_visible(|style| style.border_color(c.running))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.select(i);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .gap(SP_2)
                            .text_size(FS_MD)
                            .font_weight(FontWeight::MEDIUM)
                            .child(kind.name.clone())
                            .child(
                                div()
                                    .text_size(FS_XS)
                                    .text_color(c.text_2)
                                    .child(format!("v{}", kind.current_version)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(FS_XS)
                            .text_color(c.text_2)
                            .child(kind.id.clone()),
                    )
            }))
    }

    fn body(
        &self,
        kind: &PromptKind,
        shown: Option<&PromptVersion>,
        c: &Colors,
    ) -> gpui::AnyElement {
        let text = shown.map_or("", |v| v.body.as_str());
        let content = if text.is_empty() {
            div()
                .text_color(c.text_2)
                .child(empty_notice(&kind.id))
                .into_any_element()
        } else {
            let slot = HighlightStyle {
                color: Some(c.running.into()),
                font_weight: Some(FontWeight::SEMIBOLD),
                background_color: Some(c.selection.into()),
                ..Default::default()
            };
            let highlights = slot_ranges(text).into_iter().map(|r| (r, slot));
            div()
                .child(StyledText::new(text.to_owned()).with_highlights(highlights))
                .into_any_element()
        };
        div()
            .id("prompt-body")
            .role(Role::Document)
            .aria_label(format!("{} 본문, 읽기 전용", kind.name))
            .tab_index(0)
            .flex_none()
            .p(SP_3)
            .max_h(gpui::px(360.0))
            .overflow_y_scroll()
            .rounded(R_MD)
            .border_1()
            .border_color(c.line)
            .bg(c.rail)
            .font_family(FONT_MONO)
            .text_size(FS_SM)
            .focus_visible(|style| style.border_color(c.accent))
            .child(content)
            .into_any_element()
    }

    fn history(
        &self,
        kind: &PromptKind,
        shown: u32,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_size(FS_LG)
                    .font_weight(FontWeight::MEDIUM)
                    .pb(SP_2)
                    .child("버전 기록"),
            )
            .children(self.versions.iter().enumerate().map(|(i, v)| {
                let number = v.number;
                let is_current = number == kind.current_version;
                let active = number == shown;
                let label = format!(
                    "버전 {number}, {}, {}, {}{}",
                    v.date,
                    v.note,
                    v.origin,
                    if is_current { ", 현재 버전" } else { "" }
                );
                div()
                    .id(("prompt-version", i))
                    .role(Role::Button)
                    .aria_label(label)
                    .aria_selected(active)
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_2)
                    .py(SP_2)
                    .px(SP_2)
                    .border_t_1()
                    .border_color(c.line)
                    .text_size(FS_SM)
                    .when(active, |row| row.bg(c.selection))
                    .hover(|style| style.bg(c.selection))
                    .focus_visible(|style| style.border_1().border_color(c.accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.viewing = Some(number);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .font_weight(FontWeight::MEDIUM)
                            .child(format!("v{number}")),
                    )
                    .when(is_current, |row| {
                        row.child(
                            div()
                                .px(SP_1)
                                .rounded(R_SM)
                                .bg(c.rail)
                                .text_size(FS_XS)
                                .child("✓ 현재"),
                        )
                    })
                    .child(div().text_color(c.text_2).child(v.date.clone()))
                    .child(div().child(v.note.clone()))
                    .child(
                        div()
                            .text_size(FS_XS)
                            .text_color(c.text_2)
                            .child(format!("· {}", v.origin)),
                    )
            }))
    }
}

/// Byte ranges of every `{{…}}` slot in `text`; an unclosed `{{` is plain text.
fn slot_ranges(text: &str) -> Vec<Range<usize>> {
    let mut ranges = Vec::new();
    let mut from = 0;
    while let Some(open) = text[from..].find("{{") {
        let start = from + open;
        let Some(close) = text[start + 2..].find("}}") else {
            break;
        };
        let end = start + 2 + close + 2;
        ranges.push(start..end);
        from = end;
    }
    ranges
}

fn empty_notice(kind: &str) -> &'static str {
    if kind == "review" {
        "리뷰 지침이 비어 있어 규칙만으로 리뷰해요"
    } else {
        "본문이 비어 있어요"
    }
}

impl Render for PromptsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let stacked = f32::from(window.viewport_size().width) < STACK_W;
        let Some(kind) = self.kinds.get(self.selected).cloned() else {
            return div()
                .p(SP_5)
                .child("프롬프트 종류가 없어요")
                .into_any_element();
        };
        let shown_number = self.viewing.unwrap_or(kind.current_version);
        let shown = self
            .versions
            .iter()
            .find(|v| v.number == shown_number)
            .cloned();
        let list = self.kind_list(c, cx);
        let body = self.body(&kind, shown.as_ref(), c);
        let history = self.history(&kind, shown_number, c, cx);

        div()
            .id("prompts")
            .size_full()
            .overflow_y_scroll()
            .font_family(FONT_UI)
            .text_size(FS_MD)
            .text_color(c.text)
            .child(
                div()
                    .p(SP_5)
                    .flex()
                    .flex_col()
                    .gap(SP_4)
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(SP_3)
                            .child(
                                div()
                                    .text_size(FS_2XL)
                                    .font_weight(FontWeight::BOLD)
                                    .child("프롬프트"),
                            )
                            .child(sample_badge(c)),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(SP_4)
                            .when(stacked, |row| row.flex_col())
                            .child(
                                div()
                                    .flex_none()
                                    .when(!stacked, |l| l.w(gpui::px(200.0)))
                                    .child(list),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(SP_3)
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(SP_2)
                                            .child(
                                                div()
                                                    .text_size(FS_LG)
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(kind.name.clone()),
                                            )
                                            .child(
                                                div().text_size(FS_SM).text_color(c.text_2).child(
                                                    format!(
                                                        "{} · 버전 {} 보는 중{} · 읽기 전용",
                                                        kind.purpose,
                                                        shown_number,
                                                        if shown_number == kind.current_version {
                                                            ""
                                                        } else {
                                                            " (현재 버전 아님)"
                                                        }
                                                    ),
                                                ),
                                            ),
                                    )
                                    .child(body)
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .items_center()
                                            .gap(SP_2)
                                            .child(button(
                                                "prompt-save",
                                                "저장",
                                                ButtonKind::Primary,
                                                true,
                                                c,
                                            ))
                                            .child(button(
                                                "prompt-revert",
                                                "이 버전으로 되돌리기",
                                                ButtonKind::Secondary,
                                                true,
                                                c,
                                            ))
                                            .child(button(
                                                "prompt-pin",
                                                "지정 버전",
                                                ButtonKind::Secondary,
                                                true,
                                                c,
                                            ))
                                            .child(
                                                div().text_size(FS_XS).text_color(c.text_2).child(
                                                    "저장·되돌리기·지정 버전은 아직 연결 안 됨",
                                                ),
                                            ),
                                    )
                                    .child(history),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::samples::SampleSource;

    #[test]
    fn slots_are_found_in_order() {
        let text = "a {{x}} b {{y_z}}";
        let found: Vec<_> = slot_ranges(text).into_iter().map(|r| &text[r]).collect();
        assert_eq!(found, ["{{x}}", "{{y_z}}"]);
    }

    #[test]
    fn unclosed_or_missing_slots_are_plain_text() {
        assert!(slot_ranges("no slots").is_empty());
        assert!(slot_ranges("half {{open").is_empty());
        assert_eq!(slot_ranges("{{a}} {{b").len(), 1);
    }

    #[test]
    fn ranges_stay_on_char_boundaries_for_korean_text() {
        let text = "리뷰 {{review}} 끝";
        let r = slot_ranges(text);
        assert_eq!(&text[r[0].clone()], "{{review}}");
    }

    #[test]
    fn sample_review_is_empty_and_others_have_a_current_version_body() {
        let source = SampleSource;
        for kind in source.kinds() {
            let versions = source.versions(&kind.id);
            let current = versions.iter().find(|v| v.number == kind.current_version);
            let body = &current.expect("current version exists").body;
            assert_eq!(body.is_empty(), kind.id == "review", "{}", kind.id);
        }
    }

    #[test]
    fn selecting_a_kind_resets_the_viewed_version() {
        let mut view = PromptsView::new(Box::new(SampleSource));
        view.viewing = Some(1);
        let last = view.kinds.len() - 1;
        view.select(last);
        assert_eq!(view.viewing, None);
        assert_eq!(view.versions[0].number, view.kinds[last].current_version);
    }
}
