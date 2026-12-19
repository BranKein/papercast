use std::path::Path;

use gpui::{App, Div, Entity, FontWeight, PathPromptOptions, div, prelude::*};

use crate::{
    files::{self, Picked},
    state::{AppState, CLI_MISSING_MESSAGE},
    theme::{Colors, FONT_MONO, FONT_UI, FS_LG, FS_SM, R_LG, SP_1, SP_2, SP_3, SP_4},
    widgets::{ButtonKind, button},
};

pub fn render(state: &Entity<AppState>, c: &Colors, cx: &App) -> Option<Div> {
    let app = state.read(cx);
    let missing = app.cli_missing.as_ref()?;
    let finding = app.finding_cli;
    let retry_state = state.clone();
    let pick_state = state.clone();

    Some(
        div()
            .flex()
            .flex_col()
            .gap(SP_3)
            .p(SP_4)
            .border_1()
            .border_color(c.line)
            .rounded(R_LG)
            .bg(c.bg)
            .font_family(FONT_UI)
            .text_color(c.text)
            .child(
                div()
                    .text_size(FS_LG)
                    .font_weight(FontWeight::MEDIUM)
                    .child(CLI_MISSING_MESSAGE),
            )
            .child(div().text_size(FS_SM).child("터미널에서 설치해 주세요."))
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(FS_SM)
                    .child(install_command()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(SP_2)
                    .child(
                        button(
                            "cli-find-again",
                            if finding {
                                "찾는 중…"
                            } else {
                                "다시 찾기"
                            },
                            ButtonKind::Primary,
                            finding,
                            c,
                        )
                        .on_click(move |_, _, cx| {
                            retry_state.update(cx, |state, cx| state.find_cli(None, cx));
                        }),
                    )
                    .child(
                        button("cli-pick", "직접 고르기", ButtonKind::Secondary, finding, c)
                            .on_click(move |_, _, cx| pick_file(pick_state.clone(), cx)),
                    ),
            )
            .children(missing.selection_error.as_ref().map(|message| {
                div()
                    .text_size(FS_SM)
                    .text_color(c.fail_text)
                    .child(message.clone())
            }))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .text_size(FS_SM)
                    .text_color(c.text_2)
                    .child("찾아 본 위치")
                    .children(missing.tried.iter().map(|path| {
                        div()
                            .font_family(FONT_MONO)
                            .child(path.display().to_string())
                    })),
            ),
    )
}

fn install_command() -> String {
    let worker = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../worker");
    let directory = worker
        .canonicalize()
        .ok()
        .filter(|path| path.join("pyproject.toml").is_file())
        .map_or_else(
            || "\"<저장소 경로>/worker\"".to_owned(),
            |path| format!("'{}'", path.display().to_string().replace('\'', "'\\''")),
        );
    format!("cd {directory} && uv tool install --editable .")
}

fn pick_file(state: Entity<AppState>, cx: &mut App) {
    let isolated = state.read(cx).isolated();
    let options = PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: Some("papercast-cli 선택".into()),
    };
    match files::prompt(cx, isolated, options) {
        files::Prompt::Ready(picked) => finish_pick(&state, picked, cx),
        files::Prompt::Dialog(picked) => {
            cx.spawn(async move |cx| {
                let picked = picked.await;
                cx.update(|cx| finish_pick(&state, picked, cx));
            })
            .detach();
        }
    }
}

fn finish_pick(state: &Entity<AppState>, picked: Picked, cx: &mut App) {
    match picked {
        Picked::Paths(paths) => {
            if let Some(path) = paths.into_iter().next() {
                state.update(cx, |state, cx| state.find_cli(Some(path), cx));
            }
        }
        Picked::Cancelled => {}
        Picked::Failed => state.update(cx, |state, cx| {
            state.cli_selection_failed("파일 선택 창을 열지 못했어요.".into());
            cx.notify();
        }),
    }
}
