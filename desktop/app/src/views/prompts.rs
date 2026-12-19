//! D8: edit the worker's prompts through the shared CLI.
use std::collections::HashMap;

use gpui::{
    Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Render, Role,
    StatefulInteractiveElement, Styled, Subscription, Window, div, prelude::*, px,
};
use papercast_service::cli::{Cli, PromptDetail, PromptInfo, Result};

use crate::{
    state::{AppState, CLI_MISSING_MESSAGE},
    text_area::TextArea,
    theme::{
        Colors, FONT_MONO, FONT_UI, FS_2XL, FS_LG, FS_MD, FS_SM, FS_XS, R_MD, SP_1, SP_2, SP_3,
        SP_4, SP_5, Theme,
    },
    widgets::{ButtonKind, button},
};

const STACK_W: f32 = 800.0;
const KIND_WIDTH: gpui::Pixels = px(200.0);
const EDITOR_HEIGHT: gpui::Pixels = px(360.0);

const KINDS: [(&str, &str, &str); 4] = [
    ("review", "리뷰 본문 지시문", "리뷰에서 다룰 내용을 정해요."),
    (
        "review_rules",
        "리뷰 규칙",
        "리뷰의 출력 형식과 규칙을 정해요.",
    ),
    ("script_writer", "대본 쓰기", "팟캐스트 대본의 초안을 써요."),
    (
        "script_editor",
        "대본 다듬기",
        "대본의 표현과 흐름을 다듬어요.",
    ),
];

fn kind_labels(kind: &str) -> (&str, &str) {
    KINDS
        .iter()
        .find(|(id, _, _)| *id == kind)
        .map_or((kind, ""), |(_, name, description)| (*name, *description))
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Connection {
    Finding,
    Missing,
    Ready,
}

impl Connection {
    fn from_state(state: &AppState) -> Self {
        if state.finding_cli {
            Self::Finding
        } else if state.cli_missing.is_some() {
            Self::Missing
        } else {
            Self::Ready
        }
    }
}

enum Change {
    Save(String),
    Reset,
}

impl Change {
    fn apply(&self, cli: &mut dyn Cli, kind: &str) -> Result<()> {
        match self {
            Self::Save(text) => cli.prompt_set(kind, text),
            Self::Reset => cli.prompt_reset(kind),
        }
    }
}

struct Loaded {
    kinds: Option<Vec<PromptInfo>>,
    selected: Option<String>,
    detail: Result<Option<PromptDetail>>,
}

fn read_prompts(cli: &mut dyn Cli, selected: Option<String>, refresh_list: bool) -> Result<Loaded> {
    let kinds = refresh_list.then(|| cli.prompt_list()).transpose()?;
    let selected = if let Some(kinds) = &kinds {
        selected
            .filter(|id| kinds.iter().any(|kind| kind.kind == *id))
            .or_else(|| kinds.first().map(|kind| kind.kind.clone()))
    } else {
        selected
    };
    let detail = selected.as_deref().map(|id| cli.prompt_get(id)).transpose();
    Ok(Loaded {
        kinds,
        selected,
        detail,
    })
}

fn remember_draft(drafts: &mut HashMap<String, String>, detail: &PromptDetail, text: &str) {
    if text != detail.text {
        drafts.insert(detail.kind.clone(), text.to_owned());
    } else {
        drafts.remove(&detail.kind);
    }
}

pub struct PromptsView {
    state: Entity<AppState>,
    connection: Connection,
    editor: Entity<TextArea>,
    kinds: Vec<PromptInfo>,
    selected: Option<String>,
    detail: Option<PromptDetail>,
    drafts: HashMap<String, String>,
    request: u64,
    pending: bool,
    error: Option<String>,
    notice: Option<&'static str>,
    _subscriptions: [Subscription; 2],
}

impl PromptsView {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let connection = Connection::from_state(state.read(cx));
        let editor = cx.new(|cx| TextArea::new("", cx));
        let subscriptions = [
            cx.observe(&state, |this, state, cx| {
                let connection = Connection::from_state(state.read(cx));
                if this.connection == connection {
                    return;
                }
                this.connection = connection;
                if connection == Connection::Ready {
                    this.load(true, None, cx);
                } else {
                    // Ignore completions from the previous CLI connection.
                    this.request += 1;
                    this.pending = false;
                    this.stash_draft(cx);
                    this.detail = None;
                    this.kinds.clear();
                    this.error = None;
                    this.notice = None;
                    cx.notify();
                }
            }),
            cx.observe(&editor, |_, _, cx| cx.notify()),
        ];
        let mut view = Self {
            state,
            connection,
            editor,
            kinds: Vec::new(),
            selected: None,
            detail: None,
            drafts: HashMap::new(),
            request: 0,
            pending: false,
            error: None,
            notice: None,
            _subscriptions: subscriptions,
        };
        if connection == Connection::Ready {
            view.load(true, None, cx);
        }
        view
    }

    /// Shows the prompt `kind`, as clicking it in the list does, even while a load is
    /// still running (that load's result is then dropped).
    pub(super) fn show(&mut self, kind: &str, cx: &mut Context<Self>) {
        if self.pending {
            self.request += 1;
            self.pending = false;
        }
        self.stash_draft(cx);
        self.detail = None;
        self.selected = Some(kind.to_owned());
        self.load(self.kinds.is_empty(), None, cx);
        cx.notify();
    }

    fn stash_draft(&mut self, cx: &Context<Self>) {
        if let Some(detail) = &self.detail {
            remember_draft(&mut self.drafts, detail, self.editor.read(cx).text());
        }
    }

    fn dirty(&self, cx: &Context<Self>) -> bool {
        self.detail
            .as_ref()
            .is_some_and(|detail| self.editor.read(cx).text() != detail.text)
    }

    fn select(&mut self, kind: &str, cx: &mut Context<Self>) {
        if self.pending || self.selected.as_deref() == Some(kind) && self.detail.is_some() {
            return;
        }
        self.stash_draft(cx);
        self.detail = None;
        self.selected = Some(kind.to_owned());
        self.load(false, None, cx);
    }

    fn load(&mut self, refresh_list: bool, change: Option<Change>, cx: &mut Context<Self>) {
        if self.pending || self.connection != Connection::Ready {
            return;
        }
        self.request += 1;
        self.pending = true;
        self.error = None;
        self.notice = change.as_ref().map(|change| match change {
            Change::Save(_) => "저장하고 있어요",
            Change::Reset => "기본값으로 되돌리고 있어요",
        });
        self.editor
            .update(cx, |editor, _| editor.set_read_only(true));
        let request = self.request;
        let selected = self.selected.clone();
        let view = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| {
                    if let (Some(change), Some(kind)) = (&change, &selected) {
                        change.apply(cli, kind)?;
                    }
                    Ok((change, read_prompts(cli, selected, refresh_list)))
                },
                move |_, result, cx| {
                    view.update(cx, |this, cx| {
                        if this.request != request {
                            return;
                        }
                        this.pending = false;
                        this.notice = None;
                        this.editor
                            .update(cx, |editor, _| editor.set_read_only(false));
                        match result {
                            Ok((change, loaded)) => {
                                if let Some(change) = change {
                                    this.confirm_change(change, cx);
                                }
                                match loaded {
                                    Ok(loaded) => this.apply_loaded(loaded, cx),
                                    Err(error) => this.error = Some(error.to_string()),
                                }
                            }
                            Err(error) => this.error = Some(error.to_string()),
                        }
                        cx.notify();
                    })
                    .ok();
                },
            );
        });
        cx.notify();
    }

    fn confirm_change(&mut self, change: Change, cx: &mut Context<Self>) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        match change {
            Change::Save(text) => {
                detail.text = text;
                detail.overridden = true;
                self.notice = Some("저장했어요");
            }
            Change::Reset => {
                detail.text.clone_from(&detail.default_text);
                detail.overridden = false;
                self.notice = Some("기본값으로 되돌렸어요");
                self.editor
                    .update(cx, |editor, cx| editor.set_text(&detail.text, cx));
            }
        }
        self.drafts.remove(&detail.kind);
        if let Some(kind) = self.kinds.iter_mut().find(|kind| kind.kind == detail.kind) {
            kind.overridden = detail.overridden;
        }
    }

    fn apply_loaded(&mut self, loaded: Loaded, cx: &mut Context<Self>) {
        if let Some(kinds) = loaded.kinds {
            self.kinds = kinds;
        }
        if self.selected != loaded.selected {
            self.stash_draft(cx);
            self.detail = None;
            self.selected = loaded.selected;
        }
        match loaded.detail {
            Ok(Some(detail)) => {
                let draft = self.drafts.remove(&detail.kind);
                let text = draft.as_deref().unwrap_or(&detail.text);
                self.editor
                    .update(cx, |editor, cx| editor.set_text(text, cx));
                self.detail = Some(detail);
            }
            Ok(None) => self.detail = None,
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn revert(&mut self, cx: &mut Context<Self>) {
        if !self.pending
            && let Some(detail) = &self.detail
        {
            self.editor
                .update(cx, |editor, cx| editor.set_text(&detail.text, cx));
            self.error = None;
            self.notice = None;
            cx.notify();
        }
    }

    fn kind_list(&self, c: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex()
            .flex_col()
            .gap(SP_1)
            .children(self.kinds.iter().enumerate().map(|(i, kind)| {
                let (name, description) = kind_labels(&kind.kind);
                let active = self.selected.as_deref() == Some(&kind.kind);
                let draft = if active && self.detail.is_some() {
                    self.dirty(cx)
                } else {
                    self.drafts.contains_key(&kind.kind)
                };
                let badge = if kind.overridden {
                    "고쳐 씀"
                } else {
                    "기본값"
                };
                let id = kind.kind.clone();
                div()
                    .id(("prompt-kind", i))
                    .role(Role::Button)
                    .aria_label(format!(
                        "{name}, {badge}{}",
                        if draft { ", 저장 안 됨" } else { "" }
                    ))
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
                    .on_click(cx.listener(move |this, _, _, cx| this.select(&id, cx)))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_between()
                            .gap(SP_1)
                            .text_size(FS_MD)
                            .font_weight(FontWeight::MEDIUM)
                            .child(name.to_owned())
                            .child(div().text_size(FS_XS).text_color(c.text_2).child(badge)),
                    )
                    .child(
                        div()
                            .text_size(FS_XS)
                            .text_color(c.text_2)
                            .child(description.to_owned()),
                    )
                    .when(draft, |row| {
                        row.child(
                            div()
                                .text_size(FS_XS)
                                .text_color(c.text_2)
                                .child("저장 안 됨"),
                        )
                    })
            }))
    }

    fn empty_notice(&self, c: &Colors, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let message = match self.connection {
            Connection::Finding => Some("papercast-cli를 확인하고 있어요"),
            Connection::Missing => Some(CLI_MISSING_MESSAGE),
            Connection::Ready if self.pending => Some("프롬프트를 불러오고 있어요"),
            Connection::Ready if self.error.is_some() => None,
            Connection::Ready => Some("프롬프트 종류가 없어요"),
        };
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .children(message.map(|message| {
                div()
                    .id("prompt-load-status")
                    .role(Role::Status)
                    .text_size(FS_SM)
                    .text_color(c.text_2)
                    .child(message)
            }))
            .when_some(self.error.as_ref(), |el, error| {
                el.child(
                    div()
                        .id("prompt-load-error")
                        .role(Role::Alert)
                        .text_size(FS_SM)
                        .text_color(c.fail_text)
                        .child(format!("프롬프트를 불러오지 못했어요. {error}")),
                )
            })
            .when(self.error.is_some(), |el| {
                el.child(
                    button(
                        "prompt-retry",
                        "다시 불러오기",
                        ButtonKind::Secondary,
                        false,
                        c,
                    )
                    .self_start()
                    .on_click(cx.listener(|this, _, _, cx| this.load(true, None, cx))),
                )
            })
    }

    fn body(&self, c: &Colors, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(detail) = &self.detail else {
            return self.empty_notice(c, cx).into_any_element();
        };
        let (name, _) = kind_labels(&detail.kind);
        let dirty = self.dirty(cx);
        div()
            .flex()
            .flex_col()
            .gap(SP_3)
            .child(
                div()
                    .text_size(FS_LG)
                    .font_weight(FontWeight::MEDIUM)
                    .child(name.to_owned()),
            )
            .child(
                div()
                    .id("prompt-body")
                    .aria_label(format!("{name} 본문"))
                    .h(EDITOR_HEIGHT)
                    .child(self.editor.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_2)
                    .child(
                        button(
                            "prompt-save",
                            "저장",
                            ButtonKind::Primary,
                            self.pending || !dirty,
                            c,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.dirty(cx) {
                                let text = this.editor.read(cx).text().to_owned();
                                this.load(true, Some(Change::Save(text)), cx);
                            }
                        })),
                    )
                    .child(
                        button(
                            "prompt-revert",
                            "되돌리기",
                            ButtonKind::Secondary,
                            self.pending || !dirty,
                            c,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.revert(cx))),
                    )
                    .child(
                        button(
                            "prompt-reset",
                            "기본값으로 되돌리기",
                            ButtonKind::Secondary,
                            self.pending || !detail.overridden,
                            c,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if this.detail.as_ref().is_some_and(|detail| detail.overridden) {
                                this.load(true, Some(Change::Reset), cx);
                            }
                        })),
                    )
                    .when(dirty, |row| {
                        row.child(
                            div()
                                .text_size(FS_SM)
                                .text_color(c.text_2)
                                .child("저장하지 않은 변경이 있어요"),
                        )
                    }),
            )
            .when(!detail.placeholders.is_empty(), |body| {
                body.child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(SP_2)
                        .text_size(FS_SM)
                        .text_color(c.text_2)
                        .child("쓸 수 있는 자리표시자")
                        .children(detail.placeholders.iter().map(|name| {
                            div()
                                .font_family(FONT_MONO)
                                .child(format!("{{{{{name}}}}}"))
                        })),
                )
            })
            .into_any_element()
    }
}

impl Render for PromptsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let stacked = f32::from(window.viewport_size().width) < STACK_W;
        let list = self.kind_list(c, cx);
        let body = self.body(c, cx);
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
                            .text_size(FS_2XL)
                            .font_weight(FontWeight::BOLD)
                            .child("프롬프트"),
                    )
                    .child(
                        div()
                            .flex()
                            .gap(SP_4)
                            .when(stacked, |row| row.flex_col())
                            .when(!self.kinds.is_empty(), |row| {
                                row.child(
                                    div()
                                        .flex_none()
                                        .when(!stacked, |el| el.w(KIND_WIDTH))
                                        .child(list),
                                )
                            })
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(SP_2)
                                    .child(body)
                                    .children(self.notice.map(|message| {
                                        div()
                                            .id("prompt-write-status")
                                            .role(Role::Status)
                                            .text_size(FS_SM)
                                            .text_color(c.text_2)
                                            .child(message)
                                    }))
                                    .children(
                                        self.error.as_ref().filter(|_| self.detail.is_some()).map(
                                            |error| {
                                                div()
                                                    .id("prompt-error")
                                                    .role(Role::Alert)
                                                    .text_size(FS_SM)
                                                    .text_color(c.fail_text)
                                                    .child(error.clone())
                                            },
                                        ),
                                    ),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::FakeCli;

    #[test]
    fn cli_kinds_have_korean_labels() {
        let mut cli = FakeCli::default();
        let kinds = cli.prompt_list().unwrap();
        assert_eq!(kinds.len(), KINDS.len());
        assert_eq!(kind_labels("review").0, "리뷰 본문 지시문");
        for kind in kinds {
            let (name, description) = kind_labels(&kind.kind);
            assert_ne!(name, kind.kind);
            assert!(!description.is_empty());
        }
    }

    #[test]
    fn drafts_keep_multiline_edits_by_kind_and_drop_reverted_edits() {
        let mut cli = FakeCli::default();
        let review = cli.prompt_get("review").unwrap();
        let writer = cli.prompt_get("script_writer").unwrap();
        let mut drafts = HashMap::new();
        remember_draft(&mut drafts, &review, "첫 줄\n둘째 줄");
        remember_draft(&mut drafts, &writer, "대본 초안");
        assert_eq!(drafts.get("review").unwrap(), "첫 줄\n둘째 줄");
        remember_draft(&mut drafts, &review, &review.text);
        assert!(!drafts.contains_key("review"));
        assert_eq!(drafts.get("script_writer").unwrap(), "대본 초안");
    }

    #[test]
    fn fake_cli_rejects_invalid_edits_and_reloads_saved_and_reset_text() {
        let mut cli = FakeCli::default();
        let selected = Some("review".to_owned());
        let initial = cli.prompt_get("review").unwrap();
        let error = Change::Save("{{unknown}}".into())
            .apply(&mut cli, "review")
            .unwrap_err();
        assert!(error.to_string().contains("Unknown placeholder"));
        assert_eq!(cli.prompt_get("review").unwrap(), initial);

        for (change, overridden, text) in [
            (
                Change::Save("리뷰\n{{paper_meta}}".into()),
                true,
                "리뷰\n{{paper_meta}}",
            ),
            (Change::Reset, false, initial.default_text.as_str()),
        ] {
            change.apply(&mut cli, "review").unwrap();
            let loaded = read_prompts(&mut cli, selected.clone(), true).unwrap();
            assert_eq!(loaded.selected, selected);
            assert_eq!(loaded.kinds.unwrap()[0].overridden, overridden);
            let detail = loaded.detail.unwrap().unwrap();
            assert_eq!(detail.overridden, overridden);
            assert_eq!(detail.text, text);
        }
    }
}
