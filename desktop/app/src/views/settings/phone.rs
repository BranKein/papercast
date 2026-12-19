use std::sync::Arc;

use gpui::{Context, FontWeight, IntoElement, div, prelude::*};
use papercast_service::cli::{Cli, Error, PhoneStatus, Result};

use crate::{
    state::{DataSource, PhoneLink},
    theme::{Colors, FS_LG, FS_SM, R_LG, R_MD, SP_1, SP_2, SP_3},
    widgets::{ButtonKind, button},
};

use super::SettingsView;

pub(super) const ACTION_ID: &str = "settings-phone-action";
const CANCEL_ID: &str = "settings-phone-cancel";
const DISCONNECTED_NOTICE: &str = "이 Mac의 자격만 지웠어요. 서버에 등록된 기기는 그대로 남아요.";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Action {
    Status,
    Connect,
    Disconnect,
}

impl Action {
    fn run(self, cli: &mut dyn Cli) -> (Result<()>, Result<PhoneStatus>) {
        let result = match self {
            Self::Status => Ok(()),
            Self::Connect => cli.phone_connect(),
            Self::Disconnect => cli.phone_disconnect(),
        };
        (result, cli.phone_status())
    }
}

#[derive(Default)]
pub(super) struct PhoneCard {
    open: bool,
    cli: Option<Arc<dyn PhoneLink>>,
    pending: Option<(Action, Arc<dyn PhoneLink>)>,
    cancelling: bool,
    status: Option<PhoneStatus>,
    error: Option<String>,
    disconnected: bool,
}

impl PhoneCard {
    fn pending_action(&self) -> Option<Action> {
        self.pending.as_ref().map(|(action, _)| *action)
    }

    fn cancel_label(&self) -> Option<&'static str> {
        if self.cancelling {
            Some("취소하는 중…")
        } else if self.pending_action() == Some(Action::Connect) {
            Some("취소")
        } else {
            None
        }
    }

    fn available_action(&self) -> Option<Action> {
        // A cancellation still in flight can reach a new connect for the same home.
        if self.pending.is_none() && !self.cancelling {
            self.status.as_ref().and_then(available_action)
        } else {
            None
        }
    }
}

impl SettingsView {
    pub(super) fn set_phone_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.phone.open = open;
        if open {
            self.phone.cli = self.state.read(cx).phone_cli();
            self.run_phone(Action::Status, cx);
        } else {
            self.cancel_phone_connect(cx);
            self.phone.disconnected = false;
        }
    }

    pub(super) fn update_phone_cli(&mut self, cx: &mut Context<Self>) {
        let cli = self.state.read(cx).phone_cli();
        let same = match (&self.phone.cli, &cli) {
            (Some(previous), Some(current)) => Arc::ptr_eq(previous, current),
            (None, None) => true,
            _ => false,
        };
        if !same {
            self.cancel_phone_connect(cx);
            self.phone.cli = cli;
            self.phone.status = None;
            self.phone.error = None;
            self.phone.disconnected = false;
            if self.phone.open {
                self.run_phone(Action::Status, cx);
            }
        }
    }

    fn cancel_phone_connect(&mut self, cx: &mut Context<Self>) {
        let phone = &mut self.phone;
        let Some((Action::Connect, cli)) = &phone.pending else {
            return;
        };
        if phone.cancelling {
            return;
        }
        let cli = cli.clone();
        phone.cancelling = true;
        phone.error = None;
        cx.notify();

        let mut process = cli.session();
        let task = cx.background_spawn(async move { process.phone_cancel() });
        cx.spawn(async move |view, cx| {
            let result = task.await;
            view.update(cx, |view, cx| {
                let phone = &mut view.phone;
                phone.cancelling = false;
                if result.is_err()
                    && phone.pending_action() == Some(Action::Connect)
                    && phone
                        .cli
                        .as_ref()
                        .is_some_and(|current| Arc::ptr_eq(current, &cli))
                {
                    phone.error = Some(message_for_code("cancel_failed"));
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(in crate::views) fn connect_phone(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.phone.open || self.phone.available_action() != Some(Action::Connect) {
            return false;
        }
        self.run_phone(Action::Connect, cx);
        true
    }

    fn run_phone(&mut self, action: Action, cx: &mut Context<Self>) {
        let Some(cli) = self.phone.cli.clone() else {
            return;
        };
        if self.phone.pending.is_some() {
            return;
        }
        if action != Action::Status {
            if self.phone.available_action() != Some(action) {
                return;
            }
            self.phone.disconnected = false;
        }
        self.phone.pending = Some((action, cli.clone()));
        self.phone.error = None;
        cx.notify();

        let mut process = cli.session();
        let task = cx.background_spawn(async move { action.run(&mut *process) });
        cx.spawn(async move |view, cx| {
            let (result, status) = task.await;
            view.update(cx, |view, cx| {
                let phone = &mut view.phone;
                phone.pending = None;
                if phone
                    .cli
                    .as_ref()
                    .is_some_and(|current| Arc::ptr_eq(current, &cli))
                {
                    phone.disconnected |= action == Action::Disconnect && result.is_ok();
                    phone.error = result
                        .err()
                        .map(|error| error_message(&error, action))
                        .or_else(|| {
                            status
                                .as_ref()
                                .err()
                                .map(|error| error_message(error, Action::Status))
                        });
                    phone.status = status.ok();
                } else if phone.open {
                    view.run_phone(Action::Status, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn phone_card(&self, ui: &Colors, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state.read(cx);
        let unavailable = if state.source == DataSource::Sample {
            Some("샘플 모드에서는 폰과 연결할 수 없어요.")
        } else if state.finding_cli {
            Some("papercast-cli를 확인하는 중이에요.")
        } else if self.phone.cli.is_none() {
            Some("papercast-cli를 연결하면 폰과 연결할 수 있어요.")
        } else {
            None
        };
        let status = self.phone.status.as_ref().filter(|_| unavailable.is_none());
        let env = status.is_some_and(from_env);
        let connected = status.is_some_and(|status| status.connected);
        let action = if unavailable.is_none() {
            self.phone.available_action()
        } else {
            None
        };
        let pending = self.phone.pending_action();
        let label = match pending {
            Some(Action::Disconnect) => "연결 해제 중…",
            _ if connected => "연결 해제",
            _ => "폰과 연결하기",
        };
        let kind = if connected {
            ButtonKind::Secondary
        } else {
            ButtonKind::Primary
        };
        let control = if let Some(label) = self.phone.cancel_label() {
            let cancelling = self.phone.cancelling;
            button(CANCEL_ID, label, ButtonKind::Secondary, cancelling, ui)
                .aria_label(label)
                .when(!cancelling, |control| {
                    control.on_click(cx.listener(|this, _, _, cx| this.cancel_phone_connect(cx)))
                })
        } else {
            button(ACTION_ID, label, kind, action.is_none(), ui)
                .aria_label(label)
                .when_some(action, |control, action| {
                    control.on_click(cx.listener(move |this, _, _, cx| this.run_phone(action, cx)))
                })
        };
        let status_line = if let Some(reason) = unavailable {
            Some(reason.into())
        } else if pending == Some(Action::Connect) {
            Some(
                "브라우저에서 Google 로그인을 마쳐 주세요. 5분 안에 끝나야 해요. 탭을 닫았다면 취소를 눌러 다시 시도할 수 있어요."
                    .into(),
            )
        } else if status.is_none() && pending == Some(Action::Status) {
            Some("연결 상태를 확인하는 중이에요.".into())
        } else {
            status.map(status_message)
        };
        let missing = status.map(missing_commands).unwrap_or_default();
        div()
            .flex()
            .flex_col()
            .gap(SP_2)
            .p(SP_3)
            .rounded(R_LG)
            .border_1()
            .border_color(ui.line)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .items_center()
                    .gap(SP_2)
                    .child(div().text_size(FS_LG).font_weight(FontWeight::MEDIUM).child("폰과 연결"))
                    .child(control),
            )
            .child(div().text_size(FS_SM).text_color(ui.text_2).child(
                "이 Mac에서 만든 에피소드를 폰 앱에 올려요. Google 로그인으로 이 Mac을 내 계정에 한 번 등록해요.",
            ))
            .children(status_line.map(|line| div().text_size(FS_SM).text_color(ui.text_2).child(line)))
            .when(env, |card| {
                card.child(div().text_size(FS_SM).text_color(ui.text_2).child(
                    "환경 변수 자격은 앱에서 해제할 수 없어요",
                ))
            })
            .when(!missing.is_empty(), |card| {
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(SP_1)
                        .p(SP_2)
                        .rounded(R_MD)
                        .border_1()
                        .border_color(ui.line)
                        .text_size(FS_SM)
                        .text_color(ui.text_2)
                        .child("먼저 터미널에서 아래 세 가지를 설정해 주세요.")
                        .children(missing.into_iter().map(|command| div().child(command))),
                )
            })
            .when(self.phone.disconnected, |card| {
                card.child(div().text_size(FS_SM).text_color(ui.text_2).child(DISCONNECTED_NOTICE))
            })
            .children(self.phone.error.clone().map(|message| {
                div().text_size(FS_SM).text_color(ui.fail_text).child(message)
            }))
    }
}

fn from_env(status: &PhoneStatus) -> bool {
    status.source.as_deref() == Some("env")
}

fn available_action(status: &PhoneStatus) -> Option<Action> {
    if from_env(status) || !missing_commands(status).is_empty() {
        None
    } else if status.connected {
        Some(Action::Disconnect)
    } else {
        Some(Action::Connect)
    }
}

fn status_message(status: &PhoneStatus) -> String {
    if from_env(status) {
        "환경 변수로 연결돼 있어요".into()
    } else if !status.connected {
        "연결 안 됨".into()
    } else if let Some(id) = status.device_id.as_ref().filter(|id| !id.is_empty()) {
        let short_id: String = id.chars().take(8).collect();
        format!("연결됨 · 기기 {short_id}")
    } else {
        "연결됨".into()
    }
}

fn missing_commands(status: &PhoneStatus) -> Vec<&'static str> {
    [
        (
            status.api_base_url_set,
            "papercast-cli config set sync.api_base_url <API 주소>",
        ),
        (
            status.client_id_set,
            "papercast-cli config set sync.google_desktop_client_id <클라이언트 ID>",
        ),
        (
            status.client_secret_set,
            "papercast-cli config set sync.google_desktop_client_secret <클라이언트 시크릿>",
        ),
    ]
    .into_iter()
    .filter_map(|(set, command)| (!set).then_some(command))
    .collect()
}

fn error_message(error: &Error, action: Action) -> String {
    if let Error::Command(failure) = error
        && let Some(error) = failure.error.as_ref().filter(|error| error.code == "error")
    {
        let code = &error.message;
        // The CLI contract uses code identifiers. Never display diagnostics or stderr.
        if !code.is_empty()
            && code.len() <= 64
            && code
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte == b'_')
        {
            return message_for_code(code);
        }
    }
    match action {
        Action::Status => "연결 상태를 확인하지 못했어요.",
        Action::Connect => "연결하지 못했어요.",
        Action::Disconnect => "연결을 해제하지 못했어요.",
    }
    .into()
}

fn message_for_code(code: &str) -> String {
    match code {
        "login_cancelled" => "로그인을 취소했어요",
        "cancel_failed" => "취소하지 못했어요. 잠시 뒤 다시 눌러 주세요",
        "login_timeout" => "5분 안에 로그인하지 않아 멈췄어요. 다시 눌러 주세요",
        "browser_unavailable" => "브라우저를 열지 못했어요",
        "loopback_unavailable" => "이 Mac에서 로그인 응답을 받을 수 없어요",
        "google_exchange_failed" => {
            "Google 로그인 정보를 확인하지 못했어요. 클라이언트 ID와 시크릿을 확인해 주세요"
        }
        "google_rejected" => "Google이 로그인을 거절했어요",
        "not_invited" => "초대된 계정이 아니에요. 운영자에게 이메일 등록을 부탁해 주세요",
        "offline" => "서버에 연결하지 못했어요. 인터넷을 확인해 주세요",
        "server_error" => "서버에 문제가 있어요. 잠시 뒤 다시 해 주세요",
        "invalid_response" => "서버 응답이 올바르지 않아요",
        "keychain_write_failed" => "키체인에 저장하지 못했어요",
        "missing_api_base_url" | "missing_client_id" | "missing_client_secret" => {
            "설정이 비어 있어요"
        }
        _ => return format!("연결하지 못했어요 ({code})"),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::{Call, FakeCli, ProcessCli};

    fn configured() -> PhoneStatus {
        PhoneStatus {
            api_base_url_set: true,
            client_id_set: true,
            client_secret_set: true,
            ..PhoneStatus::default()
        }
    }

    #[test]
    fn fake_cli_connects_and_disconnects_then_reads_status() {
        let mut cli = FakeCli {
            phone: configured(),
            ..FakeCli::default()
        };
        let (result, status) = Action::Status.run(&mut cli);
        result.unwrap();
        let status = status.unwrap();
        assert_eq!(status, configured());
        assert_eq!(status_message(&status), "연결 안 됨");
        assert!(matches!(available_action(&status), Some(Action::Connect)));

        let (result, status) = Action::Connect.run(&mut cli);
        result.unwrap();
        let status = status.unwrap();
        assert!(status.connected);
        assert_eq!(status_message(&status), "연결됨 · 기기 fake-dev");
        assert!(matches!(
            available_action(&status),
            Some(Action::Disconnect)
        ));

        let (result, status) = Action::Disconnect.run(&mut cli);
        result.unwrap();
        assert_eq!(status.unwrap(), configured());
        assert_eq!(
            cli.calls,
            [
                Call::PhoneStatus,
                Call::PhoneConnect,
                Call::PhoneStatus,
                Call::PhoneDisconnect,
                Call::PhoneStatus
            ]
        );
    }

    #[test]
    fn cancellation_keeps_connect_disabled_until_both_commands_finish() {
        let mut cli = FakeCli {
            phone: configured(),
            phone_connect_error: Some("login_cancelled"),
            ..FakeCli::default()
        };
        let mut card = PhoneCard {
            pending: Some((Action::Connect, Arc::new(ProcessCli::default()))),
            status: Some(configured()),
            ..PhoneCard::default()
        };
        assert_eq!(card.cancel_label(), Some("취소"));
        assert!(card.available_action().is_none());

        card.cancelling = true;
        cli.phone_cancel().unwrap();
        assert_eq!(cli.calls, [Call::PhoneCancel]);
        assert_eq!(card.cancel_label(), Some("취소하는 중…"));

        let (result, status) = Action::Connect.run(&mut cli);
        assert_eq!(
            error_message(&result.unwrap_err(), Action::Connect),
            "로그인을 취소했어요"
        );
        card.pending = None;
        card.status = status.ok();
        assert!(card.available_action().is_none());
        card.cancelling = false;

        assert!(card.cancel_label().is_none());
        assert!(matches!(card.available_action(), Some(Action::Connect)));
    }

    #[test]
    fn environment_credentials_cannot_be_disconnected_from_the_card() {
        let status = PhoneStatus {
            connected: true,
            source: Some("env".into()),
            ..configured()
        };
        assert_eq!(status_message(&status), "환경 변수로 연결돼 있어요");
        assert!(available_action(&status).is_none());
    }

    #[test]
    fn missing_commands_include_only_unset_fields() {
        let api = "papercast-cli config set sync.api_base_url <API 주소>";
        let id = "papercast-cli config set sync.google_desktop_client_id <클라이언트 ID>";
        let secret =
            "papercast-cli config set sync.google_desktop_client_secret <클라이언트 시크릿>";
        let status = PhoneStatus::default();
        assert_eq!(missing_commands(&status), [api, id, secret]);
        assert!(available_action(&status).is_none());
        assert_eq!(
            missing_commands(&PhoneStatus {
                api_base_url_set: false,
                ..configured()
            }),
            [api]
        );
        assert_eq!(
            missing_commands(&PhoneStatus {
                client_id_set: false,
                ..configured()
            }),
            [id]
        );
        assert_eq!(
            missing_commands(&PhoneStatus {
                client_secret_set: false,
                ..configured()
            }),
            [secret]
        );
        assert!(missing_commands(&configured()).is_empty());
    }

    #[test]
    fn fake_cli_errors_map_to_korean_and_refresh_status() {
        let mut cli = FakeCli {
            phone: configured(),
            ..FakeCli::default()
        };
        for (code, message) in [
            ("login_cancelled", "로그인을 취소했어요"),
            (
                "login_timeout",
                "5분 안에 로그인하지 않아 멈췄어요. 다시 눌러 주세요",
            ),
            ("browser_unavailable", "브라우저를 열지 못했어요"),
            (
                "loopback_unavailable",
                "이 Mac에서 로그인 응답을 받을 수 없어요",
            ),
            (
                "google_exchange_failed",
                "Google 로그인 정보를 확인하지 못했어요. 클라이언트 ID와 시크릿을 확인해 주세요",
            ),
            ("google_rejected", "Google이 로그인을 거절했어요"),
            (
                "not_invited",
                "초대된 계정이 아니에요. 운영자에게 이메일 등록을 부탁해 주세요",
            ),
            (
                "offline",
                "서버에 연결하지 못했어요. 인터넷을 확인해 주세요",
            ),
            (
                "server_error",
                "서버에 문제가 있어요. 잠시 뒤 다시 해 주세요",
            ),
            ("invalid_response", "서버 응답이 올바르지 않아요"),
            ("keychain_write_failed", "키체인에 저장하지 못했어요"),
            ("missing_api_base_url", "설정이 비어 있어요"),
            ("missing_client_id", "설정이 비어 있어요"),
            ("missing_client_secret", "설정이 비어 있어요"),
            ("unknown_error", "연결하지 못했어요 (unknown_error)"),
            ("unexpected diagnostic", "연결하지 못했어요."),
        ] {
            cli.phone_connect_error = Some(code);
            cli.calls.clear();
            let (result, status) = Action::Connect.run(&mut cli);
            assert_eq!(
                error_message(&result.unwrap_err(), Action::Connect),
                message
            );
            assert_eq!(status.unwrap(), configured());
            assert_eq!(cli.calls, [Call::PhoneConnect, Call::PhoneStatus]);
        }
    }
}
