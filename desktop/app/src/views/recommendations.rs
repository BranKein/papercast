//! D2 추천: origin filter chips and a list of expandable cards, on fixed sample data.
//! Writes (queue, dismiss) are shown disabled until a real source exists.
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Window, div, prelude::*,
};

use super::samples::{Origin, Recommendation, RecommendationSource};
use crate::{
    theme::{
        Colors, FONT_SERIF, FONT_UI, FS_2XL, FS_MD, FS_SM, FS_XS, R_SM, SP_1, SP_2, SP_3, SP_5,
        Theme,
    },
    widgets::{ButtonKind, button},
};

pub struct Recommendations {
    items: Vec<Recommendation>,
    filter: Option<Origin>,
    open: Option<String>,
}

impl Recommendations {
    pub fn new(source: &dyn RecommendationSource) -> Self {
        Self {
            items: source.recommendations(),
            filter: None,
            open: None,
        }
    }

    /// Picks the origin filter and the open card, as clicking a chip and a card does.
    pub(super) fn show(
        &mut self,
        filter: Option<Origin>,
        open: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.filter = filter;
        self.open = open;
        cx.notify();
    }

    fn chips(&self, c: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let entries = std::iter::once((None, "전체"))
            .chain(Origin::ALL.map(|s| (Some(s), s.label())))
            .enumerate();
        div()
            .flex()
            .flex_wrap()
            .gap(SP_2)
            .children(entries.map(|(i, (filter, label))| {
                let active = self.filter == filter;
                let text = if active {
                    format!("✓ {label}")
                } else {
                    label.to_owned()
                };
                button(("rec-filter", i), &text, ButtonKind::Secondary, false, c)
                    .aria_selected(active)
                    .when(active, |chip| chip.bg(c.selection).border_color(c.accent))
                    .hover(|style| style.border_color(c.accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.filter = filter;
                        cx.notify();
                    }))
            }))
    }

    fn card(
        &self,
        index: usize,
        rec: &Recommendation,
        c: &Colors,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let open = self.open.as_deref() == Some(rec.id.as_str());
        let (id, id_again) = (rec.id.clone(), rec.id.clone());
        let meta = format!("{} · {} · {}", rec.authors, rec.venue, rec.year);
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .py(SP_3)
            .border_t_1()
            .border_color(c.line)
            .child(
                div()
                    .id(("rec-card", index))
                    .role(Role::Button)
                    .aria_label(format!(
                        "{}, {}, {}",
                        rec.title,
                        rec.origin.label(),
                        if open { "펼쳐짐" } else { "접힘" }
                    ))
                    .aria_expanded(open)
                    .tab_index(0)
                    .cursor_pointer()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .rounded(R_SM)
                    .hover(|style| style.bg(c.selection))
                    .focus_visible(|style| style.border_1().border_color(c.accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.open = toggled(view.open.take(), &id);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .flex()
                            .gap(SP_2)
                            .items_start()
                            .child(
                                div()
                                    .flex_1()
                                    .font_family(FONT_SERIF)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_size(FS_MD)
                                    .child(rec.title.clone()),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .px(SP_2)
                                    .rounded(R_SM)
                                    .bg(c.rail)
                                    .text_size(FS_XS)
                                    .child(rec.origin.label()),
                            ),
                    )
                    .child(div().text_size(FS_SM).text_color(c.text_2).child(meta))
                    .child(
                        div()
                            .text_size(FS_SM)
                            .child(format!("추천 이유: {}", rec.reason)),
                    ),
            )
            .when(open, |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SP_2)
                        .text_size(FS_SM)
                        .child(detail("초록", &rec.abstract_text, c))
                        .child(detail("추천 이유 전문", &rec.reason_full, c))
                        .child(detail("외부 링크", &rec.link, c)),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_2)
                    .child(
                        button(
                            ("rec-abstract", index),
                            if open { "초록 접기" } else { "초록" },
                            ButtonKind::Secondary,
                            false,
                            c,
                        )
                        .hover(|style| style.border_color(c.accent))
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.open = toggled(view.open.take(), &id_again);
                            cx.notify();
                        })),
                    )
                    .child(button(
                        ("rec-queue", index),
                        "+ 큐",
                        ButtonKind::Secondary,
                        true,
                        c,
                    ))
                    .child(button(
                        ("rec-dismiss", index),
                        "✕ 관심 없음",
                        ButtonKind::Secondary,
                        true,
                        c,
                    ))
                    .child(
                        div()
                            .text_size(FS_XS)
                            .text_color(c.text_2)
                            .child("큐에 넣기·관심 없음은 아직 연결 안 됨"),
                    ),
            )
            .into_any_element()
    }
}

/// Opening the open card closes it; opening another card switches to it.
fn toggled(open: Option<String>, id: &str) -> Option<String> {
    (open.as_deref() != Some(id)).then(|| id.to_owned())
}

fn detail(label: &str, text: &str, c: &Colors) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap(SP_1)
        .child(
            div()
                .text_size(FS_XS)
                .text_color(c.text_2)
                .child(label.to_owned()),
        )
        .child(div().child(text.to_owned()))
}

/// Cards matching the origin filter, in source order; `None` keeps everything.
fn filtered(items: &[Recommendation], filter: Option<Origin>) -> Vec<&Recommendation> {
    items
        .iter()
        .filter(|rec| filter.is_none_or(|s| rec.origin == s))
        .collect()
}

impl Render for Recommendations {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let shown = filtered(&self.items, self.filter);
        let cards: Vec<_> = shown
            .iter()
            .enumerate()
            .map(|(i, rec)| self.card(i, rec, c, cx))
            .collect();
        let empty = if self.items.is_empty() {
            Some((
                "아직 추천이 없어요. 설정 > 추천에서 키워드를 넣거나, 논문을 몇 편 넣으면 비슷한 논문을 찾아요",
                false,
            ))
        } else if shown.is_empty() {
            Some(("이 필터에 맞는 추천이 없어요", true))
        } else {
            None
        };

        div()
            .id("recommendations")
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
                    .gap(SP_3)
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
                                    .child("추천"),
                            )
                            .child(sample_badge(c)),
                    )
                    .child(self.chips(c, cx))
                    .children(empty.map(|(text, can_reset)| {
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap(SP_3)
                            .py(SP_5)
                            .text_color(c.text_2)
                            .child(text)
                            .when(can_reset, |el| {
                                el.child(
                                    button(
                                        "rec-reset",
                                        "필터 풀기",
                                        ButtonKind::Secondary,
                                        false,
                                        c,
                                    )
                                    .hover(|style| style.border_color(c.accent))
                                    .on_click(cx.listener(
                                        |view, _, _, cx| {
                                            view.filter = None;
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                    }))
                    .child(div().children(cards)),
            )
    }
}

/// Same wording as the top bar's sample marker, with the reason on this screen.
pub fn sample_badge(c: &Colors) -> impl IntoElement {
    div()
        .px(SP_2)
        .py(SP_1)
        .rounded(R_SM)
        .border_1()
        .border_color(c.wait)
        .text_size(FS_XS)
        .text_color(c.text)
        .child("샘플 데이터 · 데이터 출처가 정해질 때까지 고정된 예시예요")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::samples::SampleSource;

    fn items() -> Vec<Recommendation> {
        SampleSource.recommendations()
    }

    #[test]
    fn no_filter_keeps_all_in_order() {
        let all = items();
        let shown = filtered(&all, None);
        assert_eq!(shown.len(), all.len());
        assert_eq!(shown[0].id, all[0].id);
    }

    #[test]
    fn origin_filter_keeps_only_that_origin() {
        let all = items();
        let shown = filtered(&all, Some(Origin::Keyword));
        assert!(!shown.is_empty());
        assert!(shown.iter().all(|r| r.origin == Origin::Keyword));
    }

    #[test]
    fn toggling_opens_switches_and_closes() {
        assert_eq!(toggled(None, "a"), Some("a".into()));
        assert_eq!(toggled(Some("a".into()), "b"), Some("b".into()));
        assert_eq!(toggled(Some("a".into()), "a"), None);
    }

    #[test]
    fn sample_has_an_origin_with_no_cards_for_the_empty_filter_state() {
        let all = items();
        assert!(filtered(&all, Some(Origin::Venue)).is_empty());
    }

    #[test]
    fn sample_ids_are_unique_and_marked_example() {
        let all = items();
        let mut ids: Vec<_> = all.iter().map(|r| r.id.clone()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), all.len());
        assert!(all.iter().all(|r| r.link.starts_with("example:")));
    }
}
