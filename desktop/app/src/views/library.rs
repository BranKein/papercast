use std::{cmp::Reverse, path::PathBuf};

use gpui::{
    Context, Div, Entity, FontWeight, IntoElement, Render, Role, Subscription, Window, div,
    prelude::*, px, relative,
};
use papercast_service::{
    cli::{Item, Stage, Target, split_version_id},
    time::local_label,
};

use crate::{
    areas::{
        cli_guide,
        mini_player::{Handle, MiniPlayer},
    },
    run::RunState,
    state::{AppState, ItemDisplay},
    theme::{
        Colors, FONT_SERIF, FS_2XL, FS_LG, FS_MD, FS_SM, R_MD, SP_1, SP_2, SP_3, SP_4, SP_5, Theme,
    },
    widgets::{
        ButtonKind, StageStatus, audio_progress_text, button, stage_dot, stage_flow, status_chip,
    },
};

mod edit;
mod episode;
mod import;
mod markdown;
mod remake;
mod review;
mod subtitles;
use edit::Editor;
use episode::{DetailTab, made_info};
pub use import::FileKind as ImportFile;
use import::Importer;
use remake::Remaker;
pub use review::Document;
use review::Reader;

const STAGES: [(&str, &str); 4] = [
    ("fetch", "PDF"),
    ("review", "리뷰"),
    ("script", "대본"),
    ("audio", "오디오"),
];

#[derive(Clone, Copy)]
enum ItemChange {
    Retry,
    Remove,
    ContinueAudio,
}

pub struct Library {
    state: Entity<AppState>,
    player: Entity<MiniPlayer>,
    selected: Option<String>,
    show_all: bool,
    reader: Option<Reader>,
    changing: bool,
    editing: Option<Editor>,
    remaking: Option<Remaker>,
    importing: Option<Importer>,
    // Show a newly imported or remade item until the CLI refresh includes it.
    imported_item: Option<Item>,
    import_warnings: Vec<String>,
    _state_observer: Subscription,
    _player_observer: Subscription,
}

impl Library {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        let observer = cx.observe(&state, |_, _, cx| cx.notify());
        let player = cx.global::<Handle>().0.clone();
        let mut subtitles = player.read(cx).subtitles();
        let player_observer = cx.observe(&player, move |view, player, cx| {
            let enabled = player.read(cx).subtitles();
            let toggled = enabled != subtitles;
            subtitles = enabled;
            if view.selected.is_some()
                && view.reader.as_ref().is_none_or(|reader| {
                    reader.is_script() && (toggled || (enabled && reader.has_timings()))
                })
            {
                cx.notify();
            }
        });
        Self {
            state,
            player,
            selected: None,
            show_all: false,
            reader: None,
            changing: false,
            editing: None,
            remaking: None,
            importing: None,
            imported_item: None,
            import_warnings: Vec::new(),
            _state_observer: observer,
            _player_observer: player_observer,
        }
    }

    fn item_file(&self, item: &Item, key: &str, cx: &Context<Self>) -> Option<PathBuf> {
        let path = item.files.get(key)?.as_ref()?;
        Some(
            self.state
                .read(cx)
                .status
                .as_ref()
                .map_or_else(|| path.clone(), |status| status.home.join(path)),
        )
    }

    fn list(&self, state: &AppState, c: &Colors, cx: &Context<Self>) -> Div {
        let groups = group_items(visible_items(&state.items, self.show_all));
        let tabs = div().flex().gap(SP_2).children(
            [
                ("library-completed", "끝난 것", false),
                ("library-all", "전부", true),
            ]
            .map(|(id, label, all)| {
                let active = self.show_all == all;
                button(id, label, ButtonKind::Secondary, false, c)
                    .aria_selected(active)
                    .when(active, |tab| tab.bg(c.selection))
                    .hover(|style| style.border_color(c.accent))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.show_all = all;
                        cx.notify();
                    }))
            }),
        );

        let layout = div().flex().flex_col().gap(SP_4).child(
            div()
                .text_size(FS_2XL)
                .font_weight(FontWeight::BOLD)
                .child("라이브러리"),
        );
        if let Some(guide) = cli_guide::render(&self.state, c, cx) {
            return layout.child(guide);
        }

        layout
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(SP_3)
                    .child(tabs)
                    .child(
                        div()
                            .text_size(FS_SM)
                            .text_color(c.text_2)
                            .child("검색은 다음에"),
                    ),
            )
            .when(groups.is_empty(), |list| {
                list.child(
                    div()
                        .py(SP_5)
                        .text_color(c.text_2)
                        .child("아직 끝난 논문이 없어요. 큐에서 진행 상태를 볼 수 있어요"),
                )
            })
            .child(div().children(groups.into_iter().map(|(status, items)| {
                div()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(SP_2)
                            .mt(px(18.0))
                            .mb(px(20.0))
                            .child(status_chip(status.label(), status, c))
                            .child(
                                div()
                                    .text_color(c.text_2)
                                    .text_size(FS_SM)
                                    .child(items.len().to_string()),
                            ),
                    )
                    .children(items.into_iter().map(|item| self.list_row(item, c, cx)))
            })))
    }

    fn list_row(&self, item: &Item, c: &Colors, cx: &Context<Self>) -> impl IntoElement {
        let id = item.id.clone();
        let title = item_title(item);
        let status = stage_status(&item.status);
        let mut label = format!("{title}, {}", status.label());
        let mut metadata = short_meta(item);
        if let Some(listening) = listening_label(item) {
            label.push_str(", ");
            label.push_str(&listening);
            metadata.push_str(" · ");
            metadata.push_str(&listening);
        }
        let mut title_font = gpui::font(FONT_SERIF);
        title_font.fallbacks = Some(gpui::FontFallbacks::from_fonts(vec!["AppleMyungjo".into()]));
        div()
            .id(gpui::SharedString::from(format!("library-item-{id}")))
            .role(Role::Button)
            .aria_label(label)
            .tab_index(0)
            .cursor_pointer()
            .border_t_1()
            .border_color(c.line)
            .hover(|style| style.bg(c.selection))
            .focus_visible(|style| style.border_1().border_color(c.accent))
            .on_click(cx.listener(move |view, _, _, cx| {
                view.select_item(id.clone(), cx);
            }))
            .flex()
            .items_start()
            .gap(SP_4)
            .p(SP_3)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(SP_2)
                    .child(
                        div()
                            .font(title_font)
                            .text_size(FS_LG)
                            .whitespace_normal()
                            .child(title.to_owned()),
                    )
                    .child(div().text_color(c.text_2).text_size(FS_SM).child(metadata)),
            )
            .children(stage_flow(&item_stages(item), c))
    }

    /// The list on the 전부 (`all`) or 끝난 것 tab, or the detail of `item`: what the tabs,
    /// a row and the back button open. Closes the reader and an import form.
    pub(super) fn show(&mut self, item: Option<String>, all: bool, cx: &mut Context<Self>) {
        self.show_all = all;
        self.reader = None;
        self.importing = None;
        match item {
            Some(id) => self.select_item(id, cx),
            None => {
                self.selected = None;
                self.editing = None;
                self.remaking = None;
                self.imported_item = None;
                self.import_warnings.clear();
                cx.notify();
            }
        }
    }

    fn select_item(&mut self, id: String, cx: &mut Context<Self>) {
        if self
            .imported_item
            .as_ref()
            .is_some_and(|item| item.id != id)
        {
            self.imported_item = None;
        }
        self.selected = Some(id);
        self.editing = None;
        self.remaking = None;
        self.import_warnings.clear();
        cx.notify();
    }

    fn detail(&self, item: &Item, c: &Colors, cx: &Context<Self>) -> Div {
        let retry_id = item.id.clone();
        let remove_id = item.id.clone();
        let continue_id = item.id.clone();
        let remake_disabled = self.changing || self.editing.is_some() || self.remaking.is_some();
        let state = self.state.read(cx);

        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(SP_4)
            .child(
                button(
                    "library-back",
                    "라이브러리로",
                    ButtonKind::Secondary,
                    false,
                    c,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    view.selected = None;
                    view.editing = None;
                    view.remaking = None;
                    view.imported_item = None;
                    view.import_warnings.clear();
                    cx.notify();
                })),
            )
            .child(self.tab_strip(item, DetailTab::Info, c, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .child(paper_title(item))
                    .children(self.import_warnings.iter().map(|warning| {
                        div()
                            .text_size(FS_SM)
                            .text_color(c.wait)
                            .child(warning.clone())
                    }))
                    .child(
                        div()
                            .text_color(c.text_2)
                            .child(format!("저자 · {}", authors_text(item, usize::MAX))),
                    )
                    .child(div().text_color(c.text_2).child(format!(
                        "연도 · {} · 학회 · {}",
                        year_text(item),
                        venue_text(item)
                    )))
                    .child(
                        self.editing
                            .as_ref()
                            .filter(|editor| editor.id == item.id)
                            .map_or_else(
                                || {
                                    let id = item.id.clone();
                                    div().child(
                                        button(
                                            "edit-info",
                                            "정보 고치기",
                                            ButtonKind::Secondary,
                                            self.changing || self.remaking.is_some(),
                                            c,
                                        )
                                        .on_click(
                                            cx.listener(move |view, _, _, cx| {
                                                view.start_edit(&id, cx)
                                            }),
                                        ),
                                    )
                                },
                                |editor| {
                                    editor.form(c).child(
                                        div()
                                            .flex()
                                            .gap(SP_2)
                                            .child(
                                                button(
                                                    "edit-save",
                                                    "저장",
                                                    ButtonKind::Primary,
                                                    self.changing,
                                                    c,
                                                )
                                                .on_click(
                                                    cx.listener(|view, _, _, cx| {
                                                        view.save_edit(cx)
                                                    }),
                                                ),
                                            )
                                            .child(
                                                button(
                                                    "edit-cancel",
                                                    "취소",
                                                    ButtonKind::Secondary,
                                                    self.changing,
                                                    c,
                                                )
                                                .on_click(cx.listener(|view, _, _, cx| {
                                                    view.editing = None;
                                                    cx.notify();
                                                })),
                                            ),
                                    )
                                },
                            ),
                    )
                    .child(div().text_color(c.text_2).child(source_text(item)))
                    .child(
                        div()
                            .text_color(c.text_2)
                            .child(format!("목표 · {}", target_label(item.target))),
                    ),
            )
            .when(can_continue_import(item), |detail| {
                detail.child(
                    button(
                        "continue-import",
                        "대본·오디오 이어서 만들기",
                        ButtonKind::Primary,
                        self.changing,
                        c,
                    )
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.change_item(continue_id.clone(), ItemChange::ContinueAudio, cx);
                    })),
                )
            })
            .child(self.episode_player(item, c, cx))
            .child(
                div()
                    .w_full()
                    .child(section_heading("단계 타임라인"))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .gap(SP_3)
                            .children(STAGES.into_iter().map(|(key, label)| {
                                let display = state.item_display(item);
                                let step = timeline_step(key, label, item, display, &state.run, c);
                                if next_stage(item, display) != Some(key) {
                                    return step;
                                }
                                let id = item.id.clone();
                                step.child(
                                    button(
                                        "run-item",
                                        "지금 실행",
                                        ButtonKind::Primary,
                                        !state.can_run(),
                                        c,
                                    )
                                    .on_click(cx.listener(
                                        move |view, _, _, cx| {
                                            view.state.update(cx, |state, cx| {
                                                state.run_item(id.clone(), cx)
                                            });
                                        },
                                    )),
                                )
                            })),
                    ),
            )
            .child(
                div()
                    .child(section_heading("메모"))
                    .child(item.note.as_deref().unwrap_or("메모가 없어요").to_owned()),
            )
            .child(self.made_info_block(item, c))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SP_2)
                    .when(
                        matches!(state.item_display(item), ItemDisplay::Failed),
                        |actions| {
                            actions.child(
                                button(
                                    "retry-item",
                                    "다시 시도",
                                    ButtonKind::Secondary,
                                    self.changing,
                                    c,
                                )
                                .on_click(cx.listener(
                                    move |view, _, _, cx| {
                                        view.change_item(retry_id.clone(), ItemChange::Retry, cx)
                                    },
                                )),
                            )
                        },
                    )
                    .children(
                        [
                            (remake::OPEN_ID, "다시 만들기", false),
                            (remake::OPEN_NEW_ID, "다른 버전으로 만들기", true),
                        ]
                        .map(|(element_id, label, new_version)| {
                            let id = item.id.clone();
                            button(element_id, label, ButtonKind::Secondary, remake_disabled, c)
                                .on_click(cx.listener(move |view, _, _, cx| {
                                    view.start_remake(&id, new_version, cx);
                                }))
                        }),
                    )
                    .child(
                        button("remove-item", "빼기", ButtonKind::Danger, self.changing, c)
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.change_item(remove_id.clone(), ItemChange::Remove, cx)
                            })),
                    ),
            )
            .children(
                self.remaking
                    .as_ref()
                    .filter(|panel| panel.id == item.id)
                    .map(|panel| panel.form(item, self.changing, c, cx)),
            )
            .children(self.same_paper_block(item, state, c, cx))
    }

    fn same_paper_block(
        &self,
        item: &Item,
        state: &AppState,
        c: &Colors,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let episodes = same_paper(&state.items, item);
        if episodes.len() < 2 {
            return None;
        }

        Some(
            div()
                .w_full()
                .child(section_heading("같은 논문의 다른 에피소드"))
                .children(episodes.into_iter().map(|episode| {
                    let id = episode.id.clone();
                    let current = id == item.id;
                    let label = version_label(&id);
                    let status = match state.item_display(episode) {
                        ItemDisplay::Running { .. } => StageStatus::Running,
                        ItemDisplay::Queued => StageStatus::Todo,
                        ItemDisplay::Failed => StageStatus::Failed,
                        ItemDisplay::Finished => StageStatus::Done,
                    };
                    let rows = made_info(episode);
                    let accessible_label = if current {
                        format!("{label}, 지금 보는 것, {}", status.label())
                    } else {
                        format!("{label}, {}", status.label())
                    };
                    div()
                        .id(gpui::SharedString::from(format!(
                            "library-paper-episode-{id}"
                        )))
                        .role(Role::Button)
                        .aria_label(accessible_label)
                        .aria_selected(current)
                        .tab_index(0)
                        .cursor_pointer()
                        .border_t_1()
                        .border_color(c.line)
                        .hover(|style| style.bg(c.selection))
                        .focus_visible(|style| style.border_1().border_color(c.accent))
                        .on_click(
                            cx.listener(move |view, _, _, cx| view.select_item(id.clone(), cx)),
                        )
                        .flex()
                        .flex_col()
                        .gap(SP_1)
                        .p(SP_2)
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(SP_2)
                                .child(div().font_weight(FontWeight::MEDIUM).child(label))
                                .when(current, |row| {
                                    row.child(div().text_color(c.text_2).child("지금 보는 것"))
                                })
                                .child(status_chip(status.label(), status, c)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(SP_1)
                                .text_size(FS_SM)
                                .text_color(c.text_2)
                                .when(rows.is_empty(), |block| block.child("엔진 기록 없음"))
                                .children(rows.into_iter().map(|(label, value)| {
                                    div().child(format!("{label} · {value}"))
                                })),
                        )
                })),
        )
    }

    fn detail_item<'a>(&'a self, id: &str, cx: &'a gpui::App) -> Option<&'a Item> {
        self.state
            .read(cx)
            .items
            .iter()
            .find(|item| item.id == id)
            .or_else(|| self.imported_item.as_ref().filter(|item| item.id == id))
    }

    pub(super) fn start_remake(&mut self, id: &str, new_version: bool, cx: &mut Context<Self>) {
        if self.changing
            || self.editing.is_some()
            || self.importing.is_some()
            || self.remaking.is_some()
        {
            return;
        }
        let Some(item) = self.detail_item(id, cx).cloned() else {
            return;
        };
        let panel = Remaker::new(&item, new_version, cx);
        let session = panel.session();
        self.remaking = Some(panel);
        cx.notify();

        let library = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                |cli| cli.engines(),
                move |_, result, cx| {
                    library
                        .update(cx, |view, cx| {
                            if let Some(panel) = view
                                .remaking
                                .as_mut()
                                .filter(|panel| panel.session() == session)
                            {
                                panel.load_engines(result, cx);
                                cx.notify();
                            }
                        })
                        .ok();
                },
            );
        });
    }

    fn submit_remake(&mut self, cx: &mut Context<Self>) {
        if self.changing {
            return;
        }
        let Some(panel) = &self.remaking else {
            return;
        };
        let id = panel.id.clone();
        let Some((unit, options)) = self
            .detail_item(&id, cx)
            .and_then(|item| panel.request(item, cx))
        else {
            return;
        };
        let as_new = options.as_new;
        let panel = self.remaking.as_mut().unwrap();
        panel.error = None;
        panel.set_busy(true, cx);
        let session = panel.session();
        self.changing = true;
        cx.notify();

        let library = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| cli.remake(&id, unit.key(), &options),
                move |state, result, cx| {
                    if result.is_ok() {
                        state.refresh(cx);
                    }
                    library
                        .update(cx, |view, cx| {
                            view.changing = false;
                            if let Some(panel) = view
                                .remaking
                                .as_mut()
                                .filter(|panel| panel.session() == session)
                            {
                                match result {
                                    Ok(item) if as_new => {
                                        view.select_item(item.id.clone(), cx);
                                        view.imported_item = Some(item);
                                    }
                                    Ok(_) => view.remaking = None,
                                    Err(error) => {
                                        panel.error = Some(error.to_string());
                                        panel.set_busy(false, cx);
                                    }
                                }
                            }
                            cx.notify();
                        })
                        .ok();
                },
            );
        });
    }

    /// 정보 고치기 on the detail of `id`, with `year` typed into the form, then 저장 if `save`.
    pub(super) fn edit_item(
        &mut self,
        id: &str,
        year: Option<&str>,
        save: bool,
        cx: &mut Context<Self>,
    ) {
        self.start_edit(id, cx);
        if let (Some(year), Some(editor)) = (year, &self.editing) {
            editor.set_year(year, cx);
        }
        if save {
            self.save_edit(cx);
        }
    }

    /// The 리뷰 or 대본 tab of the open detail.
    pub(super) fn show_document(&mut self, document: Document, cx: &mut Context<Self>) {
        let path = self.selected.as_deref().and_then(|id| {
            let item = self.detail_item(id, cx)?;
            self.item_file(item, document.key(), cx)
        });
        if let Some(path) = path {
            self.open_document(document, path, cx);
        }
    }

    /// What 재생 (이어서 듣기 when `resume` and there is a point) on the detail of `id` does.
    pub(super) fn play_episode(&mut self, id: &str, resume: bool, cx: &mut Context<Self>) {
        let Some(item) = self.detail_item(id, cx).cloned() else {
            return;
        };
        let Some(path) = self.item_file(&item, "audio", cx) else {
            return;
        };
        let start = resume
            .then(|| self.player.read(cx).resume_point(&item, cx))
            .flatten();
        let has_script = episode::tab_available(&item, DetailTab::Script);
        let title = item_title(&item).to_owned();
        self.player.update(cx, |player, cx| {
            player.play(item.id.clone(), path, title, start, has_script, cx);
        });
    }

    fn start_edit(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.changing || self.remaking.is_some() || self.importing.is_some() {
            return;
        }
        let item = self.detail_item(id, cx).cloned();
        if let Some(item) = item {
            self.editing = Some(Editor::new(&item, cx));
            cx.notify();
        }
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.editing.as_mut() else {
            return;
        };
        if self.changing {
            return;
        }
        let fields = match editor.fields(cx) {
            Ok(Some(fields)) => fields,
            Ok(None) => {
                self.editing = None;
                cx.notify();
                return;
            }
            Err(message) => {
                editor.error = Some(message);
                cx.notify();
                return;
            }
        };
        editor.error = None;
        let id = editor.id.clone();
        self.changing = true;
        cx.notify();
        let library = cx.weak_entity();
        self.state.update(cx, |state, cx| {
            let job_id = id.clone();
            state.with_cli(
                cx,
                move |cli| cli.edit_item(&job_id, &fields).map(drop),
                move |state, result, cx| {
                    let saved = result.is_ok();
                    let failure = result.err().map(|error| error.to_string());
                    if saved {
                        state.refresh(cx);
                    }
                    library
                        .update(cx, |view, cx| {
                            view.changing = false;
                            // A form for another paper (or none) means the user already moved on.
                            if let Some(editor) =
                                view.editing.as_mut().filter(|editor| editor.id == id)
                            {
                                if saved {
                                    view.editing = None;
                                } else {
                                    editor.error = failure;
                                }
                            }
                            cx.notify();
                        })
                        .ok();
                },
            );
        });
    }

    fn change_item(&mut self, id: String, change: ItemChange, cx: &mut Context<Self>) {
        if self.changing {
            return;
        }
        self.changing = true;
        cx.notify();
        let library = cx.weak_entity();
        let job_id = id.clone();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| match change {
                    ItemChange::Retry => cli.retry(&job_id, None).map(drop),
                    ItemChange::Remove => cli.remove(&job_id, false).map(drop),
                    ItemChange::ContinueAudio => cli.set_target(&job_id, Target::Audio).map(drop),
                },
                move |state, result, cx| {
                    let removed = matches!(change, ItemChange::Remove) && result.is_ok();
                    match result {
                        Ok(()) => state.refresh(cx),
                        Err(error) => {
                            state.error = Some(error.to_string());
                            cx.notify();
                        }
                    }
                    library
                        .update(cx, |view, cx| {
                            view.changing = false;
                            if removed && view.selected.as_deref() == Some(&id) {
                                view.selected = None;
                                view.reader = None;
                                view.imported_item = None;
                                view.import_warnings.clear();
                            }
                            cx.notify();
                        })
                        .ok();
                },
            );
        });
    }
}

impl Render for Library {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let state = self.state.read(cx);
        let selected = self
            .selected
            .as_ref()
            .and_then(|id| state.items.iter().find(|item| &item.id == id));
        if selected.is_some() {
            self.imported_item = None;
        }
        let selected = selected.or_else(|| {
            self.imported_item
                .as_ref()
                .filter(|item| self.selected.as_deref() == Some(item.id.as_str()))
        });
        if self.importing.is_some()
            || self
                .remaking
                .as_ref()
                .is_some_and(|panel| selected.is_none_or(|item| item.id != panel.id))
        {
            self.remaking = None;
        }
        let (page, content) = match (&self.importing, selected, &self.reader) {
            (Some(importer), _, _) => ("library-import", importer.form(self.changing, c, cx)),
            (None, Some(item), Some(reader)) => {
                ("library-reader", self.document(item, reader, c, cx))
            }
            (None, Some(item), None) => ("library-detail", self.detail(item, c, cx)),
            (None, None, _) => {
                self.selected = None;
                self.editing = None;
                self.reader = None;
                ("library-list", self.list(state, c, cx))
            }
        };

        div()
            .id(page)
            .size_full()
            .overflow_y_scroll()
            .text_size(FS_MD)
            .text_color(c.text)
            .child(
                div()
                    .p(SP_5)
                    .flex()
                    .flex_col()
                    .gap(SP_3)
                    .children(
                        state
                            .error
                            .as_ref()
                            .filter(|_| state.cli_missing.is_none())
                            .map(|error| {
                                div()
                                    .text_size(FS_SM)
                                    .text_color(c.fail_text)
                                    .child(error.clone())
                            }),
                    )
                    .child(content),
            )
    }
}

fn timeline_step(
    key: &str,
    label: &'static str,
    item: &Item,
    display: ItemDisplay<'_>,
    run: &RunState,
    c: &Colors,
) -> Div {
    let stage = item.stages.get(key);
    let progress = run.audio_progress(&item.id, key);
    let (status, marker) = match display {
        ItemDisplay::Running { stage, last } if stage == key => (StageStatus::Running, last),
        _ => {
            let stored = stage.filter(|stage| stage.state != "running");
            (item_stage_status(key, stored, item.target), false)
        }
    };
    let metadata = stage_metadata(stage);
    div()
        .flex_1()
        .min_w_0()
        .whitespace_normal()
        .flex()
        .flex_col()
        .gap(SP_1)
        .border_t_1()
        .border_color(c.line)
        .py(SP_2)
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(SP_2)
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label))
                .child(stage_dot(status, c))
                .child(status.label())
                .when(marker, |el| el.child("(마지막 단계)")),
        )
        .when_some(progress, |el, pct| {
            el.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .text_size(FS_SM)
                    .text_color(c.text_2)
                    .child(div().w_full().h(SP_1).bg(c.line).rounded(R_MD).when_some(
                        pct,
                        |track, pct| {
                            track.child(
                                div()
                                    .h_full()
                                    .w(relative(f32::from(pct.min(100)) / 100.0))
                                    .bg(c.running)
                                    .rounded(R_MD),
                            )
                        },
                    ))
                    .child(audio_progress_text(pct)),
            )
        })
        .children(metadata.into_iter().map(|line| {
            div()
                .min_w_0()
                .text_size(FS_SM)
                .text_color(c.text_2)
                .child(line)
        }))
        .children(stage.and_then(|stage| {
            stage.error.as_deref().map(|error| {
                div()
                    .min_w_0()
                    .text_size(FS_SM)
                    .text_color(if stage.state == "failed" {
                        c.fail_text
                    } else {
                        c.text_2
                    })
                    .whitespace_normal()
                    .child(stage_error_text(error))
            })
        }))
}

/// The stage "지금 실행" would start next; only waiting items have one.
fn next_stage(item: &Item, display: ItemDisplay<'_>) -> Option<&'static str> {
    if display != ItemDisplay::Queued {
        return None;
    }
    STAGES
        .into_iter()
        .map(|(key, _)| key)
        .find(|key| item_stage_status(key, item.stages.get(*key), item.target) == StageStatus::Todo)
}

fn stage_error_text(code: &str) -> String {
    match code {
        "tts_not_installed" => "음성 만들기 도구(TTS)가 설치되지 않았어요. docs/ops/deploy.md의 'TTS 설치'대로 설치한 뒤 다시 실행해 주세요.",
        "audio_error" => "오디오를 만들다 실패했어요. 다시 실행해 보고, 계속되면 실행 기록을 확인해 주세요.",
        "pdf_required" => "논문 PDF를 구하지 못했어요.",
        "usage_low" | "limit_reached" => "사용량 한도로 대기 중이에요.",
        "script_missing" => "대본 파일이 없어요. 대본 단계부터 다시 실행해 주세요.",
        _ => code,
    }
    .to_owned()
}

fn recorded_text(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|value| !value.trim().is_empty())
}

fn recorded_model(stage: &Stage) -> Option<&str> {
    recorded_text(&stage.model_used).or_else(|| recorded_text(&stage.model))
}

fn stage_metadata(stage: Option<&Stage>) -> Vec<String> {
    if stage.is_some_and(|stage| stage.imported) {
        return Vec::new();
    }
    // The worker counts failed attempts only, so a first-try success has 0.
    let mut metadata = Vec::new();
    if let Some(stage) = stage {
        if stage.attempts >= 1 {
            metadata.push(format!("실패 {}회", stage.attempts));
        }
        metadata.extend(
            [recorded_text(&stage.engine), recorded_model(stage)]
                .into_iter()
                .flatten()
                .map(str::to_owned),
        );
        if stage.fallback_used {
            metadata.push("폴백".into());
        }
        metadata.extend(
            stage
                .started_at
                .iter()
                .filter(|value| !value.trim().is_empty())
                .map(|date| format!("시작 {}", local_label(date))),
        );
    }
    metadata
}

pub(super) fn section_heading(text: &'static str) -> Div {
    div()
        .pb(SP_2)
        .text_size(FS_LG)
        .font_weight(FontWeight::SEMIBOLD)
        .child(text)
}

fn paper_title(item: &Item) -> Div {
    div()
        .font_family(FONT_SERIF)
        .text_size(FS_2XL)
        .child(item_title(item).to_owned())
}

const UNKNOWN: &str = "알 수 없음";

/// Names up to `shown`, then "외 N명"; empty when no author is known.
fn authors_text(item: &Item, shown: usize) -> String {
    let names: Vec<_> = item
        .authors
        .iter()
        .map(|name| name.trim())
        .filter(|name| !name.is_empty())
        .collect();
    match names.len() {
        0 => UNKNOWN.into(),
        len if len <= shown => names.join(", "),
        len => format!("{} 외 {}명", names[..shown].join(", "), len - shown),
    }
}

fn year_text(item: &Item) -> String {
    item.year.map_or(UNKNOWN.into(), |year| year.to_string())
}

fn venue_text(item: &Item) -> String {
    item.venue
        .as_deref()
        .map(str::trim)
        .filter(|venue| !venue.is_empty())
        .unwrap_or(UNKNOWN)
        .into()
}

/// One line for the list: first author and the rest as a count, year, venue.
fn short_meta(item: &Item) -> String {
    format!(
        "{} · {} · {}{}",
        authors_text(item, 1),
        year_text(item),
        venue_text(item),
        if is_imported(item) {
            " · 가져옴"
        } else {
            ""
        }
    )
}

fn listening_label(item: &Item) -> Option<String> {
    item.files.get("audio")?.as_ref()?;
    match &item.listening {
        None => Some("안 들음".into()),
        Some(listening) if listening.state == "finished" => Some("다 들음".into()),
        Some(listening) if listening.state == "in_progress" => {
            let minutes = (listening.position_s / 60.0) as u64;
            Some(if minutes == 0 {
                "듣는 중 1분 미만".into()
            } else {
                format!("듣는 중 {minutes}분")
            })
        }
        Some(_) => None,
    }
}

fn sync_label(item: &Item) -> Option<String> {
    match item.sync.as_ref()?.state.as_str() {
        "uploaded" => Some("폰에 올림".into()),
        "pending" => Some("폰에 올리기 대기".into()),
        "failed" => Some("폰에 올리지 못함 · 다음 실행에 다시 시도해요".into()),
        _ => None,
    }
}

fn is_imported(item: &Item) -> bool {
    item.stages.values().any(|stage| stage.imported)
}

fn source_text(item: &Item) -> String {
    if !is_imported(item) {
        return format!("출처 · {} · {}", item.source.kind, item.source.reference);
    }
    let imported: Vec<_> = [
        ("audio", "audio", "오디오"),
        ("review", "review", "리뷰"),
        ("fetch", "pdf", "PDF"),
    ]
    .into_iter()
    .filter(|(stage, file, _)| {
        item.stages.get(*stage).and_then(StageStatus::from_import) == Some(StageStatus::Imported)
            && item.files.get(*file).is_some_and(Option::is_some)
    })
    .map(|(_, _, label)| label)
    .collect();
    if imported.is_empty() {
        "출처 · 가져옴".into()
    } else {
        format!("출처 · 가져옴 ({})", imported.join(", "))
    }
}

fn can_continue_import(item: &Item) -> bool {
    item.target == Target::Review
        && item.stages.get("review").and_then(StageStatus::from_import)
            == Some(StageStatus::Imported)
        && item
            .stages
            .get("script")
            .is_some_and(|stage| stage.state == "pending")
}

fn item_title(item: &Item) -> &str {
    item.title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or(&item.id)
}

fn visible_items(items: &[Item], show_all: bool) -> Vec<&Item> {
    let mut items: Vec<_> = items
        .iter()
        .filter(|item| show_all || matches!(item.status.as_str(), "ready" | "done"))
        .collect();
    items.sort_by_key(|item| Reverse(item.updated_at.as_deref()));
    items
}

fn group_items(items: Vec<&Item>) -> Vec<(StageStatus, Vec<&Item>)> {
    use StageStatus::*;
    let (mut running, mut pending, mut failed, mut done) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for item in items {
        match stage_status(&item.status) {
            Running => running.push(item),
            Failed => failed.push(item),
            Done => done.push(item),
            _ => pending.push(item),
        }
    }
    [
        (Running, running),
        (Todo, pending),
        (Failed, failed),
        (Done, done),
    ]
    .into_iter()
    .filter(|(_, items)| !items.is_empty())
    .collect()
}

fn target_label(target: Target) -> &'static str {
    match target {
        Target::Review => "리뷰만",
        Target::Script => "대본까지",
        Target::Audio => "팟캐스트",
    }
}

fn same_paper<'a>(items: &'a [Item], current: &'a Item) -> Vec<&'a Item> {
    if current.source.kind == "import" {
        return Vec::new();
    }

    let mut episodes: Vec<_> = items
        .iter()
        .filter(|item| {
            item.source.kind == current.source.kind
                && item.source.reference == current.source.reference
        })
        .collect();
    if episodes.iter().all(|item| item.id != current.id) {
        episodes.push(current);
    }
    episodes.sort_by_key(|item| (split_version_id(&item.id).1, item.id.as_str()));
    episodes
}

fn version_label(id: &str) -> String {
    match split_version_id(id).1 {
        Some(version) => format!("버전 {version}"),
        None => "원본".into(),
    }
}

fn stage_status(state: &str) -> StageStatus {
    match state {
        "running" | "in_progress" => StageStatus::Running,
        "done" | "ready" => StageStatus::Done,
        "failed" => StageStatus::Failed,
        "skip" | "skipped" => StageStatus::Skip,
        _ => StageStatus::Todo,
    }
}

fn item_stage_status(key: &str, stage: Option<&Stage>, target: Target) -> StageStatus {
    if let Some(status) = stage.and_then(StageStatus::from_import) {
        return status;
    }
    let status = stage_status(stage.map_or("", |stage| &stage.state));
    match (key, status) {
        ("script", StageStatus::Todo) if target < Target::Script => StageStatus::Skip,
        ("audio", StageStatus::Todo) if target < Target::Audio => StageStatus::Skip,
        _ => status,
    }
}

fn item_stages(item: &Item) -> [(&'static str, StageStatus); 4] {
    STAGES.map(|(key, label)| {
        (
            label,
            item_stage_status(key, item.stages.get(key), item.target),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::{Cli, FakeCli, ImportFields, Listening};

    #[test]
    fn same_paper_matches_kind_and_reference_and_sorts_versions_numerically() {
        let mut original = crate::sample::sample_cli().items.remove(0);
        original.id = "paper".into();
        original.source.kind = "arxiv".into();
        let version = |id: &str| Item {
            id: id.into(),
            ..original.clone()
        };
        let mut other_kind = version("other-kind");
        other_kind.source.kind = "doi".into();
        let mut other_reference = version("other-reference");
        other_reference.source.reference.push_str("-other");
        let mut imported = version("import");
        imported.source.kind = "import".into();
        let items = [
            version("paper-v10"),
            other_kind,
            version("paper-v2"),
            other_reference,
            imported.clone(),
            original.clone(),
        ];
        let current = version("paper-v3");

        assert_eq!(
            same_paper(&items, &current)
                .into_iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            ["paper", "paper-v2", "paper-v3", "paper-v10"],
        );
        assert_eq!(same_paper(&items, &items[2]).len(), 3);
        assert!(same_paper(&items, &imported).is_empty());
    }

    #[test]
    fn version_labels_require_a_numeric_suffix() {
        assert_eq!(version_label("paper"), "원본");
        assert_eq!(version_label("paper-version"), "원본");
        assert_eq!(version_label("paper-v2-more"), "원본");
        assert_eq!(version_label("paper-v10"), "버전 10");
    }

    #[test]
    fn only_a_waiting_item_offers_its_first_unfinished_stage() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.target = Target::Audio;
        item.status = "queued".into();
        for (key, state) in [("fetch", "done"), ("review", "done"), ("script", "pending")] {
            item.stages.get_mut(key).unwrap().state = state.into();
        }
        assert_eq!(next_stage(&item, ItemDisplay::Queued), Some("script"));
        assert_eq!(next_stage(&item, ItemDisplay::Finished), None);
    }

    #[test]
    fn stage_errors_explain_known_codes_and_preserve_unknown_codes() {
        for (code, expected) in [
            (
                "tts_not_installed",
                "음성 만들기 도구(TTS)가 설치되지 않았어요. docs/ops/deploy.md의 'TTS 설치'대로 설치한 뒤 다시 실행해 주세요.",
            ),
            (
                "audio_error",
                "오디오를 만들다 실패했어요. 다시 실행해 보고, 계속되면 실행 기록을 확인해 주세요.",
            ),
            (
                "script_missing",
                "대본 파일이 없어요. 대본 단계부터 다시 실행해 주세요.",
            ),
            ("pdf_required", "논문 PDF를 구하지 못했어요."),
            ("usage_low", "사용량 한도로 대기 중이에요."),
            ("limit_reached", "사용량 한도로 대기 중이에요."),
            ("unknown_error", "unknown_error"),
        ] {
            assert_eq!(stage_error_text(code), expected);
        }
    }

    #[test]
    fn stage_metadata_omits_empty_values() {
        let stage = Stage {
            attempts: 2,
            engine: Some("claude".into()),
            model: Some(String::new()),
            started_at: Some("   ".into()),
            ..Stage::default()
        };
        assert_eq!(stage_metadata(Some(&stage)), ["실패 2회", "claude"]);
        assert!(stage_metadata(None).is_empty());
        let stage = Stage {
            engine: Some(String::new()),
            model: Some("model".into()),
            started_at: Some("2026-12-07".into()),
            ..stage
        };
        assert_eq!(
            stage_metadata(Some(&stage)),
            ["실패 2회", "model", "시작 2026-12-07"]
        );
    }

    #[test]
    fn stage_metadata_prefers_the_actual_model_and_shows_fallback() {
        let stage = Stage {
            engine: Some("codex".into()),
            model: Some("requested".into()),
            model_used: Some("gpt-6.2-sol".into()),
            fallback_used: true,
            ..Stage::default()
        };
        assert_eq!(
            stage_metadata(Some(&stage)),
            ["codex", "gpt-6.2-sol", "폴백"]
        );
    }

    #[test]
    fn lists_completed_items_first_by_recency_and_can_include_unfinished_items() {
        let mut items = crate::sample::sample_cli().items;
        items[2].status = "done".into();
        items[2].updated_at = Some("2026-12-07T00:00:00Z".into());
        items[0].updated_at = Some("2026-12-08T00:00:00Z".into());
        items[5].updated_at = None;
        assert_eq!(visible_items(&items, false), vec![&items[2], &items[1]]);
        let all = visible_items(&items, true);
        assert_eq!(all.len(), items.len());
        assert_eq!(&all[..2], &[&items[0], &items[2]]);
        assert_eq!(all.last(), Some(&&items[5]));
        assert_eq!(item_title(&items[5]), items[5].id);
        let mut item = items[5].clone();
        assert_eq!(short_meta(&item), "알 수 없음 · 알 수 없음 · 알 수 없음");
        item.authors = vec![
            "Ada Kim".into(),
            " ".into(),
            "Bo Lee".into(),
            "Cy Oh".into(),
        ];
        item.year = Some(2024);
        item.venue = Some(" ICML ".into());
        assert_eq!(short_meta(&item), "Ada Kim 외 2명 · 2024 · ICML");
        assert_eq!(authors_text(&item, usize::MAX), "Ada Kim, Bo Lee, Cy Oh");
        item.authors.truncate(1);
        assert_eq!(authors_text(&item, 1), "Ada Kim");
    }

    #[test]
    fn groups_library_items_by_status_and_keeps_recency_within_each_group() {
        use StageStatus::*;
        let template = crate::sample::sample_cli().items.remove(0);
        let items = [
            ("failed", "2026-12-08"),
            ("ready", "2026-12-07"),
            ("queued", "2026-12-06"),
            ("in_progress", "2026-12-05"),
            ("running", "2026-12-09"),
            ("pending", "2026-12-10"),
            ("done", "2026-12-11"),
        ]
        .map(|(status, date)| Item {
            id: status.into(),
            status: status.into(),
            updated_at: Some(date.into()),
            ..template.clone()
        });

        assert_eq!(
            group_items(visible_items(&items, true)),
            vec![
                (Running, vec![&items[4], &items[3]]),
                (Todo, vec![&items[5], &items[2]]),
                (Failed, vec![&items[0]]),
                (Done, vec![&items[6], &items[1]]),
            ]
        );
        assert_eq!(
            group_items(visible_items(&items, false)),
            vec![(Done, vec![&items[6], &items[1]])]
        );
        assert!(group_items(Vec::new()).is_empty());
    }

    #[test]
    fn maps_worker_stages_and_preserves_recorded_stage_results_beyond_target() {
        use StageStatus::*;
        for (state, expected) in [
            ("pending", Todo),
            ("running", Running),
            ("done", Done),
            ("failed", Failed),
            ("skipped", Skip),
            ("ready", Done),
            ("in_progress", Running),
        ] {
            assert_eq!(stage_status(state), expected);
        }
        let stage = Stage {
            state: "done".into(),
            ..Stage::default()
        };
        assert_eq!(
            item_stage_status("script", Some(&stage), Target::Review),
            Done
        );
        assert_eq!(item_stage_status("script", None, Target::Review), Skip);
        assert_eq!(item_stage_status("audio", None, Target::Script), Skip);
        assert_eq!(item_stage_status("fetch", None, Target::Review), Todo);
    }

    #[test]
    fn marks_imports_and_only_lists_files_supplied_at_import() {
        let mut cli = FakeCli::default();
        let mut item = cli
            .import_item(&ImportFields {
                title: "Imported paper".into(),
                review: Some("review.md".into()),
                pdf: Some("paper.pdf".into()),
                ..ImportFields::default()
            })
            .unwrap()
            .item;
        assert!(short_meta(&item).contains("가져옴"));
        assert_eq!(source_text(&item), "출처 · 가져옴 (리뷰, PDF)");
        assert!(can_continue_import(&item));
        assert_eq!(item_stages(&item)[1].1, StageStatus::Imported);

        item = cli.set_target(&item.id, Target::Audio).unwrap();
        item.files
            .insert("audio".into(), Some("generated.m4a".into()));
        assert_eq!(source_text(&item), "출처 · 가져옴 (리뷰, PDF)");
        assert!(!can_continue_import(&item));

        let item = cli
            .import_item(&ImportFields {
                title: "Listen only".into(),
                audio: Some("episode.m4a".into()),
                ..ImportFields::default()
            })
            .unwrap()
            .item;
        assert_eq!(source_text(&item), "출처 · 가져옴 (오디오)");
        assert_eq!(item_stages(&item)[2].1, StageStatus::ImportedSkipped);
        assert!(!can_continue_import(&item));
    }

    #[test]
    fn sync_labels_follow_state() {
        let mut item = crate::sample::sample_cli().items.remove(0);
        assert_eq!(sync_label(&item), None);
        for (state, expected) in [
            ("uploaded", Some("폰에 올림")),
            ("pending", Some("폰에 올리기 대기")),
            (
                "failed",
                Some("폰에 올리지 못함 · 다음 실행에 다시 시도해요"),
            ),
            ("unknown", None),
        ] {
            item.sync = Some(papercast_service::cli::SyncState {
                state: state.into(),
                error: Some("upload_error".into()),
                uploaded_at: None,
            });
            assert_eq!(sync_label(&item).as_deref(), expected);
        }
    }

    #[test]
    fn listening_labels_follow_audio_availability_and_progress() {
        let mut item = FakeCli::default()
            .import_item(&ImportFields {
                title: "Imported episode".into(),
                audio: Some("episode.m4a".into()),
                ..ImportFields::default()
            })
            .unwrap()
            .item;
        assert_eq!(listening_label(&item).as_deref(), Some("안 들음"));
        for (state, position_s, expected) in [
            ("in_progress", 59.0, "듣는 중 1분 미만"),
            ("in_progress", 60.0, "듣는 중 1분"),
            ("in_progress", 125.0, "듣는 중 2분"),
            ("finished", 125.0, "다 들음"),
        ] {
            item.listening = Some(Listening {
                state: state.into(),
                position_s,
                duration_s: Some(125.0),
                updated_at: None,
            });
            assert_eq!(listening_label(&item).as_deref(), Some(expected));
        }
        item.files.insert("audio".into(), None);
        assert_eq!(listening_label(&item), None);
        item.listening = None;
        assert_eq!(listening_label(&item), None);
    }
}
