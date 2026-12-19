//! D11: the "논문 넣기" dialog. Reading references, searching and duplicate checks are the
//! CLI's job (`papercast-cli add`); this file only collects input and shows what came back.
use gpui::{
    Context, Div, Entity, FocusHandle, FontWeight, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Render, Role, StatefulInteractiveElement, Styled, Window, deferred, div,
    prelude::*, px,
};

use papercast_service::cli::{AddOptions, AddResult, CommandFailure, Error, Result, Target};

use crate::{
    actions::TogglePlayback,
    state::AppState,
    theme::{Colors, FONT_UI, FS_LG, FS_SM, FS_XS, R_LG, R_MD, SP_1, SP_2, SP_3, SP_4, Theme},
    widgets::{ButtonKind, button},
};

// ---- pure logic -------------------------------------------------------------------------

/// One reference per line: trimmed, blank lines dropped, repeats dropped (first one stays).
fn parse_refs(text: &str) -> Vec<String> {
    let mut refs: Vec<String> = Vec::new();
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        if !refs.iter().any(|seen| seen == line) {
            refs.push(line.to_owned());
        }
    }
    refs
}

fn options(target: Target, now: bool, note: &str) -> AddOptions {
    let note = note.trim();
    AddOptions {
        target: Some(target),
        tier: now.then_some(0),
        note: (!note.is_empty()).then(|| note.to_owned()),
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Outcome {
    Added,
    InQueue,
    InLibrary,
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
struct Row {
    reference: String,
    outcome: Outcome,
}

impl Row {
    fn text(&self) -> String {
        let (glyph, what) = match &self.outcome {
            Outcome::Added => ("✓", "큐에 넣었어요"),
            Outcome::InQueue => ("·", "이미 큐에 있어요"),
            Outcome::InLibrary => ("·", "이미 라이브러리에 있어요"),
            Outcome::Failed(message) => ("✕", message.as_str()),
        };
        format!("{glyph} {} — {what}", self.reference)
    }
}

enum Report {
    Rows(Vec<Row>),
    Error(String),
}

/// Pairs each requested reference with what the CLI said about it. The CLI handles the
/// references in order and lists failures separately, so successes line up with the rest.
fn rows(refs: &[String], done: Vec<(bool, String)>, errors: Vec<(String, String)>) -> Vec<Row> {
    let mut done = done.into_iter();
    refs.iter()
        .map(|reference| {
            let outcome = match errors.iter().find(|(failed, _)| failed == reference) {
                Some((_, message)) => Outcome::Failed(message.clone()),
                None => match done.next() {
                    Some((true, _)) => Outcome::Added,
                    Some((false, status)) if matches!(status.as_str(), "ready" | "done") => {
                        Outcome::InLibrary
                    }
                    Some((false, _)) => Outcome::InQueue,
                    None => Outcome::Failed("결과를 받지 못했어요".into()),
                },
            };
            Row {
                reference: reference.clone(),
                outcome,
            }
        })
        .collect()
}

fn failure_text(failure: &CommandFailure) -> String {
    match &failure.error {
        Some(error) => error.message.clone(),
        None => failure.stderr.trim().to_owned(),
    }
}

fn error_text(error: &Error) -> String {
    match error {
        Error::Command(failure) => failure_text(failure),
        other => other.to_string(),
    }
}

fn report(refs: &[String], result: &Result<AddResult>) -> Report {
    match result {
        Ok(result) => Report::Rows(rows(
            refs,
            result
                .created
                .iter()
                .zip(&result.items)
                .map(|(created, item)| (*created, item.status.clone()))
                .collect(),
            result
                .errors
                .iter()
                .map(|e| (e.reference.clone(), e.message.clone()))
                .collect(),
        )),
        // Some references failed: the CLI exits 1 but still lists what it did with the rest.
        Err(Error::Command(failure)) => {
            let data = failure.data.as_ref();
            let list = |key: &str| data.and_then(|d| d.get(key)).and_then(|v| v.as_array());
            match (list("errors"), list("items"), list("created")) {
                (Some(errors), Some(items), Some(created)) => Report::Rows(rows(
                    refs,
                    created
                        .iter()
                        .zip(items)
                        .map(|(created, item)| {
                            let status = item.get("status").and_then(|s| s.as_str());
                            (
                                created.as_bool().unwrap_or(false),
                                status.unwrap_or_default().to_owned(),
                            )
                        })
                        .collect(),
                    errors
                        .iter()
                        .map(|e| {
                            let field = |key: &str| {
                                e.get(key)
                                    .and_then(|v| v.as_str())
                                    .unwrap_or_default()
                                    .to_owned()
                            };
                            (field("ref"), field("message"))
                        })
                        .collect(),
                )),
                _ => Report::Error(failure_text(failure)),
            }
        }
        Err(error) => Report::Error(error_text(error)),
    }
}

// ---- the dialog ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum Field {
    Refs,
    Note,
}

const LINE_H: gpui::Pixels = px(20.0);

pub struct AddPaper {
    state: Entity<AppState>,
    open: bool,
    busy: bool,
    refs: String,
    note: String,
    target: Target,
    now: bool,
    rows: Vec<Row>,
    error: Option<String>,
    refs_focus: FocusHandle,
    note_focus: FocusHandle,
    /// Where focus was before the dialog opened; given back on close.
    restore: Option<FocusHandle>,
}

impl AddPaper {
    pub fn new(state: Entity<AppState>, cx: &mut Context<Self>) -> Self {
        Self {
            state,
            open: false,
            busy: false,
            refs: String::new(),
            note: String::new(),
            target: Target::Review,
            now: true,
            rows: Vec::new(),
            error: None,
            refs_focus: cx.focus_handle(),
            note_focus: cx.focus_handle(),
            restore: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens with empty fields; while already open it only brings focus back to the input.
    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            self.open = true;
            self.restore = window.focused(cx);
            self.refs.clear();
            self.note.clear();
            self.rows.clear();
            self.error = None;
            self.target = Target::Review;
            self.now = true;
        }
        window.focus(&self.refs_focus, cx);
        cx.notify();
    }

    /// Opens the dialog with `refs` in the input, and submits them when `submit` is set,
    /// as typing them and pressing [넣기] does.
    pub(crate) fn open_with(
        &mut self,
        refs: &str,
        submit: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open(window, cx);
        if !self.busy {
            self.refs = refs.to_owned();
        }
        if submit {
            self.submit(window, cx);
        }
    }

    pub(crate) fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        if let Some(previous) = self.restore.take() {
            window.focus(&previous, cx);
        }
        cx.notify();
    }

    fn active_field(&self, window: &Window) -> Option<Field> {
        if self.refs_focus.is_focused(window) {
            Some(Field::Refs)
        } else if self.note_focus.is_focused(window) {
            Some(Field::Note)
        } else {
            None
        }
    }

    fn type_text(&mut self, text: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(field) = self.active_field(window) else {
            return;
        };
        match field {
            Field::Refs => self
                .refs
                .push_str(&text.replace("\r\n", "\n").replace('\r', "\n")),
            // The note is one line: line breaks from a paste become spaces.
            Field::Note => self.note.extend(
                text.chars()
                    .map(|ch| if ch.is_control() { ' ' } else { ch }),
            ),
        }
        self.error = None;
        cx.notify();
    }

    // shortcut: no IME composition, caret movement or selection. Keys are appended at the end;
    // Korean typed through the system input method may arrive as separate jamo. Upgrade by
    // implementing `EntityInputHandler` and `window.handle_input` when a shared text input lands.
    fn key_down(
        &mut self,
        event: &gpui::KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &event.keystroke;
        let command = key.modifiers.platform;
        match key.key.as_str() {
            "escape" => self.close(window, cx),
            "enter" if command => self.submit(window, cx),
            _ => {
                let Some(field) = self.active_field(window) else {
                    return;
                };
                match (key.key.as_str(), field) {
                    ("backspace", Field::Refs) => {
                        self.refs.pop();
                    }
                    ("backspace", Field::Note) => {
                        self.note.pop();
                    }
                    ("enter", Field::Refs) => self.type_text("\n", window, cx),
                    ("enter", Field::Note) => self.submit(window, cx),
                    ("v", _) if command => {
                        let pasted = cx.read_from_clipboard().and_then(|item| item.text());
                        self.type_text(&pasted.unwrap_or_default(), window, cx);
                    }
                    _ => match &key.key_char {
                        Some(text)
                            if !command
                                && !key.modifiers.control
                                && !text.chars().any(char::is_control) =>
                        {
                            self.type_text(text, window, cx)
                        }
                        _ => return,
                    },
                }
            }
        }
        self.error = None;
        cx.stop_propagation();
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let refs = parse_refs(&self.refs);
        if self.busy || refs.is_empty() {
            return;
        }
        self.busy = true;
        self.error = None;
        self.rows.clear();
        let options = options(self.target, self.now, &self.note);
        let dialog = cx.entity();
        let handle = window.window_handle();
        let request = refs.clone();
        self.state.update(cx, |state, cx| {
            state.with_cli(
                cx,
                move |cli| cli.add(&request, &options),
                move |state, result, cx| {
                    state.refresh(cx);
                    handle
                        .update(cx, |_, window, cx| {
                            dialog
                                .update(cx, |dialog, cx| dialog.finish(&refs, &result, window, cx))
                        })
                        .ok();
                },
            );
        });
        cx.notify();
    }

    fn finish(
        &mut self,
        refs: &[String],
        result: &Result<AddResult>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = false;
        if self.open {
            match report(refs, result) {
                Report::Error(message) => self.error = Some(message),
                Report::Rows(rows) if rows.iter().all(|row| row.outcome == Outcome::Added) => {
                    self.close(window, cx);
                }
                Report::Rows(rows) => {
                    // Only the failures stay in the input, so [넣기] again retries just those.
                    self.refs = rows
                        .iter()
                        .filter(|row| matches!(row.outcome, Outcome::Failed(_)))
                        .map(|row| row.reference.as_str())
                        .collect::<Vec<_>>()
                        .join("\n");
                    self.rows = rows;
                }
            }
        }
        cx.notify();
    }
}

fn target_label(target: Target) -> &'static str {
    match target {
        Target::Review => "리뷰만",
        Target::Script => "대본까지",
        Target::Audio => "팟캐스트",
    }
}

fn caret(c: &Colors) -> Div {
    div().flex_none().w(px(1.0)).h(FS_LG).bg(c.accent)
}

fn choice(
    id: &'static str,
    label: &str,
    selected: bool,
    c: &'static Colors,
) -> gpui::Stateful<Div> {
    let kind = if selected {
        ButtonKind::Primary
    } else {
        ButtonKind::Secondary
    };
    button(id, label, kind, false, c)
        .role(Role::RadioButton)
        .aria_label(format!("{label}{}", if selected { ", 선택됨" } else { "" }))
}

fn labeled(label: &'static str, c: &Colors, body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(SP_1)
        .child(div().text_size(FS_XS).text_color(c.text_2).child(label))
        .child(body)
}

#[allow(clippy::too_many_arguments)]
fn input(
    id: &'static str,
    label: &'static str,
    placeholder: &'static str,
    text: &str,
    focus: &FocusHandle,
    multiline: bool,
    focused: bool,
    c: &'static Colors,
) -> gpui::Stateful<Div> {
    let lines: Vec<&str> = text.split('\n').collect();
    let last = lines.len() - 1;
    let body = if text.is_empty() {
        vec![
            div()
                .flex()
                .items_center()
                .min_h(LINE_H)
                .when(focused, |el| el.child(caret(c)))
                .child(div().text_color(c.text_2).child(placeholder)),
        ]
    } else {
        lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                div()
                    .flex()
                    .items_center()
                    .min_h(LINE_H)
                    .child(div().min_w_0().child((*line).to_owned()))
                    .when(focused && i == last, |el| el.child(caret(c)))
            })
            .collect()
    };
    let focus_on_click = focus.clone();
    div()
        .id(id)
        .role(if multiline {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        })
        .aria_label(label)
        .track_focus(focus)
        .tab_index(0)
        .cursor_text()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.focus(&focus_on_click, cx)
        })
        .flex()
        .flex_col()
        .when(multiline, |el| el.h(px(112.0)).overflow_y_scroll())
        .when(!multiline, |el| {
            el.justify_center().h(px(32.0)).overflow_hidden()
        })
        .px(SP_2)
        .py(SP_1)
        .rounded(R_MD)
        .border_1()
        .border_color(if focused { c.accent } else { c.line })
        .bg(c.bg)
        .text_size(FS_SM)
        .text_color(c.text)
        .children(body)
}

impl Render for AddPaper {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = cx.global::<Theme>().colors();
        let can_submit = !self.busy && !parse_refs(&self.refs).is_empty();
        let max_w = f32::from(window.viewport_size().width) - 32.0;
        let refs_focused = self.refs_focus.is_focused(window);
        let note_focused = self.note_focus.is_focused(window);
        let any_failed = self
            .rows
            .iter()
            .any(|row| matches!(row.outcome, Outcome::Failed(_)));

        let targets = [Target::Review, Target::Script, Target::Audio]
            .into_iter()
            .map(|target| {
                choice(
                    ["add-review", "add-script", "add-audio"][target as usize],
                    target_label(target),
                    self.target == target,
                    c,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.target = target;
                    cx.notify();
                }))
            });
        let zones = [
            ("add-now", "지금 바로", true),
            ("add-mine", "내가 넣은 것", false),
        ]
        .into_iter()
        .map(|(id, label, now)| {
            choice(id, label, self.now == now, c).on_click(cx.listener(move |this, _, _, cx| {
                this.now = now;
                cx.notify();
            }))
        });

        let panel = div()
            .id("add-paper")
            .role(Role::Dialog)
            .aria_label("논문 넣기")
            .key_context("AddPaper")
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_key_down(cx.listener(|this, event, window, cx| this.key_down(event, window, cx)))
            // The space key is bound to play/pause on the shell; here it types a space.
            .on_action(
                cx.listener(|this, _: &TogglePlayback, window, cx| this.type_text(" ", window, cx)),
            )
            .flex()
            .flex_col()
            .gap(SP_3)
            .p(SP_4)
            .w(px(520.0))
            .max_w(px(max_w))
            .max_h_full()
            .overflow_y_scroll()
            .rounded(R_LG)
            .border_1()
            .border_color(c.line)
            .bg(c.bg)
            .text_color(c.text)
            .font_family(FONT_UI)
            .text_size(FS_SM)
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(FS_LG)
                    .child("논문 넣기"),
            )
            .child(labeled(
                "arXiv ID, DOI, 주소, PDF 파일 경로 — 한 줄에 하나씩",
                c,
                input(
                    "add-refs",
                    "논문 참조",
                    "예: 2611.01234",
                    &self.refs,
                    &self.refs_focus,
                    true,
                    refs_focused,
                    c,
                ),
            ))
            .child(labeled(
                "목표 단계",
                c,
                div().flex().gap(SP_2).children(targets),
            ))
            .child(labeled("구역", c, div().flex().gap(SP_2).children(zones)))
            .child(labeled(
                "메모 (선택)",
                c,
                input(
                    "add-note",
                    "메모",
                    "",
                    &self.note,
                    &self.note_focus,
                    false,
                    note_focused,
                    c,
                ),
            ))
            .when(!self.rows.is_empty(), |el| {
                el.child(
                    div()
                        .id("add-result")
                        .role(Role::Status)
                        .flex()
                        .flex_col()
                        .gap(SP_1)
                        .children(self.rows.iter().map(|row| {
                            div()
                                .text_color(match row.outcome {
                                    Outcome::Failed(_) => c.fail_text,
                                    _ => c.text_2,
                                })
                                .child(row.text())
                        }))
                        .when(any_failed, |el| {
                            el.child(
                                div()
                                    .text_color(c.text_2)
                                    .child("PDF 파일 경로를 붙여 넣어도 돼요."),
                            )
                        }),
                )
            })
            .when_some(self.error.clone(), |el, message| {
                el.child(
                    div()
                        .id("add-error")
                        .role(Role::Alert)
                        .text_color(c.fail_text)
                        .child(format!("✕ {message}")),
                )
            })
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(SP_2)
                    .child(
                        button("add-cancel", "취소", ButtonKind::Secondary, false, c)
                            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                    )
                    .child(
                        button(
                            "add-submit",
                            if self.busy { "넣는 중…" } else { "넣기" },
                            ButtonKind::Primary,
                            !can_submit,
                            c,
                        )
                        .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            );

        deferred(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .py(SP_4)
                .bg(c.scrim)
                .occlude()
                .child(panel),
        )
        .with_priority(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample::sample_cli;
    use papercast_service::cli::{AddError, Call, Cli, CliError, ProcessCli};

    fn refs(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn input_becomes_trimmed_unique_references() {
        assert_eq!(
            parse_refs("  2611.01234 \n\n10.1145/1\r\n2611.01234\n   \nhttps://x.org/a.pdf"),
            refs(&["2611.01234", "10.1145/1", "https://x.org/a.pdf"])
        );
        assert!(parse_refs(" \n\t\n").is_empty());
    }

    #[test]
    fn options_follow_the_choices() {
        let now = options(Target::Audio, true, "  read first ");
        assert_eq!(
            (now.target, now.tier, now.note.as_deref()),
            (Some(Target::Audio), Some(0), Some("read first"))
        );
        let mine = options(Target::Review, false, "   ");
        assert_eq!((mine.tier, mine.note), (None, None));
    }

    #[test]
    fn fake_cli_add_gets_the_options_and_reports_each_reference() {
        let mut cli = sample_cli();
        let asked = refs(&["2611.01234", "2699.00001"]);
        let opts = options(Target::Script, true, "hi");
        let result = cli.add(&asked, &opts);
        assert_eq!(cli.calls.last(), Some(&Call::Add(asked.clone(), opts)));
        let Report::Rows(rows) = report(&asked, &result) else {
            panic!("expected rows");
        };
        assert_eq!(rows[0].outcome, Outcome::InQueue);
        assert_eq!(rows[1].outcome, Outcome::Added);
        assert_eq!(rows[0].text(), "· 2611.01234 — 이미 큐에 있어요");
    }

    #[test]
    fn finished_items_count_as_already_in_the_library() {
        let got = rows(
            &refs(&["a", "b"]),
            vec![(false, "ready".into()), (false, "queued".into())],
            vec![],
        );
        assert_eq!(got[0].outcome, Outcome::InLibrary);
        assert_eq!(got[1].outcome, Outcome::InQueue);
    }

    #[test]
    fn failed_references_are_matched_by_name_and_successes_keep_their_order() {
        let got = rows(
            &refs(&["a", "bad", "c"]),
            vec![(true, "queued".into()), (true, "queued".into())],
            vec![("bad".into(), "못 찾았어요".into())],
        );
        assert_eq!(got[0].outcome, Outcome::Added);
        assert_eq!(got[1].outcome, Outcome::Failed("못 찾았어요".into()));
        assert_eq!(got[2].outcome, Outcome::Added);
    }

    #[test]
    fn partial_failure_reads_the_data_of_the_failed_command() {
        use std::os::unix::fs::PermissionsExt;
        // A stand-in CLI that does what `papercast-cli add` does when one reference fails.
        let script = std::env::temp_dir().join(format!("add-paper-cli-{}", std::process::id()));
        std::fs::write(
            &script,
            "#!/bin/sh\necho '{\"v\":1,\"ok\":false,\"error\":{\"code\":\"error\",\"message\":\"bad: nope\"},\"data\":{\"items\":[{\"status\":\"queued\"}],\"created\":[true],\"errors\":[{\"ref\":\"bad\",\"code\":\"error\",\"message\":\"nope\"}]}}'\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        let mut cli = ProcessCli {
            binary: script.clone(),
            home: None,
        };
        let asked = refs(&["ok", "bad"]);
        let result = cli.add(&asked, &AddOptions::default());
        std::fs::remove_file(&script).ok();
        let Report::Rows(rows) = report(&asked, &result) else {
            panic!("expected rows, got {result:?}");
        };
        assert_eq!(rows[0].outcome, Outcome::Added);
        assert_eq!(rows[1].outcome, Outcome::Failed("nope".into()));
    }

    #[test]
    fn a_failure_without_data_is_one_error_line() {
        let failure = papercast_service::cli::CommandFailure {
            exit_code: Some(2),
            error: Some(CliError {
                code: "usage".into(),
                message: "At least one reference is required".into(),
            }),
            data: None,
            stderr: String::new(),
        };
        match report(&refs(&["x"]), &Err(Error::Command(Box::new(failure)))) {
            Report::Error(message) => assert_eq!(message, "At least one reference is required"),
            Report::Rows(_) => panic!("expected an error"),
        }
        let listed = AddResult {
            items: vec![],
            created: vec![],
            errors: vec![AddError {
                reference: "x".into(),
                code: "error".into(),
                message: "no".into(),
            }],
        };
        let Report::Rows(rows) = report(&refs(&["x"]), &Ok(listed)) else {
            panic!("expected rows");
        };
        assert_eq!(rows[0].outcome, Outcome::Failed("no".into()));
    }
}
