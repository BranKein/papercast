use std::collections::{BTreeMap, HashMap};

use papercast_service::cli::{EngineStatus, Item, Target};

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub title: String,
    pub body: String,
}

pub fn notices(old: &[Item], new: &[Item]) -> Vec<Notice> {
    let previous: HashMap<_, _> = old.iter().map(|item| (item.id.as_str(), item)).collect();
    let mut notices = Vec::new();
    let mut quota_notified = false;
    for item in new {
        let Some(before) = previous.get(item.id.as_str()) else {
            continue;
        };
        let title = item.title.as_deref().unwrap_or(&item.id);
        if item.status == "ready" && before.status != "ready" {
            let result = match item.target {
                Target::Audio => "팟캐스트",
                Target::Review | Target::Script => "리뷰",
            };
            notices.push(Notice {
                title: "논문 준비됨".into(),
                body: format!("{title} {result} 준비됨"),
            });
        } else if item.status == "failed" && before.status != "failed" {
            notices.push(Notice {
                title: "논문 실패".into(),
                body: format!("{title} 만들다 실패했어요"),
            });
        } else if waiting_quota(item) && !waiting_quota(before) && !quota_notified {
            notices.push(Notice {
                title: "한도 기다림".into(),
                body: "사용량 한도 때문에 잠시 멈췄어요".into(),
            });
            quota_notified = true;
        }
    }
    notices
}

/// Claude or Codex lost its executable or its login since the previous status.
pub fn engine_notices(
    old: &BTreeMap<String, EngineStatus>,
    new: &BTreeMap<String, EngineStatus>,
) -> Vec<Notice> {
    let mut notices = Vec::new();
    for (name, now) in new {
        let Some(before) = old.get(name) else {
            continue;
        };
        let label = match name.as_str() {
            "claude" => "Claude",
            "codex" => "Codex",
            other => other,
        };
        let body = if before.installed && !now.installed {
            format!("{label} 실행 파일을 찾을 수 없어요")
        } else if before.logged_in == Some(true) && now.logged_in == Some(false) {
            format!("{label} 로그인이 풀렸어요. 터미널에서 다시 로그인해 주세요")
        } else {
            continue;
        };
        notices.push(Notice {
            title: "연결 끊김".into(),
            body,
        });
    }
    notices
}

#[cfg(target_os = "macos")]
pub fn send(notice: &Notice) {
    let script = script(notice);
    std::thread::spawn(move || {
        // shortcut: osascript works without an app bundle; switch to UNUserNotificationCenter when the app is bundled (pc-xmi.14).
        // Notifications are optional, so process failures must not become app errors.
        let _ = std::process::Command::new("osascript")
            .arg("-e")
            .arg(script)
            .output();
    });
}

#[cfg(not(target_os = "macos"))]
pub fn send(_notice: &Notice) {}

#[cfg(any(target_os = "macos", test))]
fn applescript_string(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

#[cfg(any(target_os = "macos", test))]
fn script(notice: &Notice) -> String {
    format!(
        "display notification \"{}\" with title \"{}\"",
        applescript_string(&notice.body),
        applescript_string(&notice.title)
    )
}

fn waiting_quota(item: &Item) -> bool {
    item.status == "blocked"
        && item
            .stages
            .values()
            .any(|stage| stage.state == "waiting_quota")
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::Stage;

    #[test]
    fn applescript_strings_escape_quotes_backslashes_and_line_breaks() {
        assert_eq!(applescript_string(""), "");
        assert_eq!(
            applescript_string("논문 \"A\" \\ path\nnext\rline"),
            "논문 \\\"A\\\" \\\\ path\\nnext\\rline"
        );
    }

    #[test]
    fn notification_script_escapes_body_and_title() {
        assert_eq!(
            script(&Notice {
                title: "논문 \"A\"".into(),
                body: "C:\\papers\n준비됨".into(),
            }),
            "display notification \"C:\\\\papers\\n준비됨\" with title \"논문 \\\"A\\\"\""
        );
    }

    fn item(id: &str, status: &str) -> Item {
        let mut item = crate::sample::sample_cli().items.remove(0);
        item.id = id.into();
        item.title = Some("논문 A".into());
        item.status = status.into();
        item.stages.clear();
        item
    }

    fn blocked(id: &str, state: &str) -> Item {
        let mut item = item(id, "blocked");
        item.stages.insert(
            "review".into(),
            Stage {
                state: state.into(),
                ..Stage::default()
            },
        );
        item
    }

    #[test]
    fn ready_transition_uses_target() {
        for (target, result) in [
            (Target::Audio, "팟캐스트"),
            (Target::Review, "리뷰"),
            (Target::Script, "리뷰"),
        ] {
            let old = item("a", "in_progress");
            let mut new = item("a", "ready");
            new.target = target;
            assert_eq!(
                notices(&[old], &[new]),
                vec![Notice {
                    title: "논문 준비됨".into(),
                    body: format!("논문 A {result} 준비됨"),
                }]
            );
        }
    }

    #[test]
    fn failed_transition() {
        assert_eq!(
            notices(&[item("a", "in_progress")], &[item("a", "failed")]),
            vec![Notice {
                title: "논문 실패".into(),
                body: "논문 A 만들다 실패했어요".into(),
            }]
        );
    }

    #[test]
    fn quota_transitions_are_combined_even_when_status_stays_blocked() {
        let old = [item("a", "in_progress"), blocked("b", "needs_pdf")];
        let new = [blocked("a", "waiting_quota"), blocked("b", "waiting_quota")];
        assert_eq!(
            notices(&old, &new),
            vec![Notice {
                title: "한도 기다림".into(),
                body: "사용량 한도 때문에 잠시 멈췄어요".into(),
            }]
        );
    }

    fn engine(installed: bool, logged_in: Option<bool>) -> EngineStatus {
        let mut engine = crate::sample::sample_cli()
            .status
            .engines
            .remove("claude")
            .unwrap();
        engine.installed = installed;
        engine.logged_in = logged_in;
        engine
    }

    fn engines(claude: EngineStatus, codex: EngineStatus) -> BTreeMap<String, EngineStatus> {
        BTreeMap::from([("claude".into(), claude), ("codex".into(), codex)])
    }

    #[test]
    fn lost_executable_or_login_notifies_once_per_transition() {
        let good = engines(engine(true, Some(true)), engine(true, Some(true)));
        let lost = engines(engine(false, Some(true)), engine(true, Some(false)));
        assert_eq!(
            engine_notices(&good, &lost),
            vec![
                Notice {
                    title: "연결 끊김".into(),
                    body: "Claude 실행 파일을 찾을 수 없어요".into(),
                },
                Notice {
                    title: "연결 끊김".into(),
                    body: "Codex 로그인이 풀렸어요. 터미널에서 다시 로그인해 주세요".into(),
                },
            ]
        );
        assert!(engine_notices(&lost, &lost).is_empty());
    }

    #[test]
    fn unknown_login_and_recovery_are_silent() {
        let good = engines(engine(true, Some(true)), engine(true, Some(true)));
        let unknown = engines(engine(true, None), engine(true, None));
        let missing = BTreeMap::new();
        assert!(engine_notices(&good, &unknown).is_empty());
        assert!(engine_notices(&unknown, &good).is_empty());
        assert!(engine_notices(&missing, &good).is_empty());
        let out = engines(engine(true, Some(false)), engine(false, None));
        assert!(engine_notices(&out, &good).is_empty());
    }

    #[test]
    fn missing_title_uses_id() {
        for (status, body) in [
            ("ready", "a 팟캐스트 준비됨"),
            ("failed", "a 만들다 실패했어요"),
        ] {
            let mut new = item("a", status);
            new.title = None;
            assert_eq!(notices(&[item("a", "queued")], &[new])[0].body, body);
        }
    }

    #[test]
    fn new_items_are_ignored() {
        let new = [
            item("b", "ready"),
            item("c", "failed"),
            blocked("d", "waiting_quota"),
        ];
        assert!(notices(&[item("a", "queued")], &new).is_empty());
    }

    #[test]
    fn first_snapshot_is_silent() {
        let new = [
            item("a", "ready"),
            item("b", "failed"),
            blocked("c", "waiting_quota"),
        ];
        assert!(notices(&[], &new).is_empty());
    }

    #[test]
    fn unchanged_states_are_silent() {
        let items = [
            item("a", "ready"),
            item("b", "failed"),
            blocked("c", "waiting_quota"),
        ];
        assert!(notices(&items, &items).is_empty());
    }

    #[test]
    fn other_blocked_states_and_unblocked_quota_stages_are_silent() {
        let old = [item("a", "queued"), item("b", "queued")];
        let mut unblocked = blocked("b", "waiting_quota");
        unblocked.status = "in_progress".into();
        assert!(notices(&old, &[blocked("a", "needs_pdf"), unblocked]).is_empty());
    }
}
