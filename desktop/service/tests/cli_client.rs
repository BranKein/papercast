use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use papercast_service::cli::*;
use serde_json::{Value, json};

fn item() -> Value {
    json!({
        "id": "arxiv-2611.01234", "title": "Attention Sinks",
        "source": {"kind": "arxiv", "ref": "2611.01234"},
        "target": "audio", "status": "in_progress",
        "stages": {
            "fetch": {"state": "done"},
            "review": {"state": "running", "attempts": 1, "engine": "claude", "model": "test", "started_at": "now"},
            "script": {"state": "pending"}, "audio": {"state": "pending"}
        },
        "position": 1.5, "tier": 1, "note": null,
        "files": {"pdf": "library/paper/paper.pdf", "review": null, "script": null, "audio": null},
        "created_at": "before", "updated_at": "now", "future_field": {"anything": true}
    })
}

struct Fixture {
    directory: PathBuf,
    cli: ProcessCli,
}
impl Fixture {
    fn new(data: Value) -> Self {
        Self::response(
            json!({"v": 1, "ok": true, "data": data, "future": true}).to_string(),
            0,
        )
    }
    fn response(response: String, exit: i32) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let directory = std::env::temp_dir().join(format!(
            "papercast-cli-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let binary = directory.join("fake cli.sh");
        fs::write(directory.join("response"), response).unwrap();
        fs::write(&binary, format!("#!/bin/sh\ncd -- \"$(dirname -- \"$0\")\" || exit 1\nprintf '%s\\n' \"$@\" > args\ncat response\nprintf diagnostic >&2\nexit {exit}\n")).unwrap();
        fs::set_permissions(&binary, fs::Permissions::from_mode(0o700)).unwrap();
        Self {
            cli: ProcessCli {
                binary,
                home: Some(directory.join("some home")),
            },
            directory,
        }
    }
    fn assert_args(&self, args: &[&str]) {
        let actual = fs::read_to_string(self.directory.join("args")).unwrap();
        let mut expected = vec![
            "--json".to_owned(),
            "--home".into(),
            self.cli.home.as_ref().unwrap().to_str().unwrap().into(),
        ];
        expected.extend(args.iter().map(|s| s.to_string()));
        assert_eq!(actual.lines().collect::<Vec<_>>(), expected);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn item_and_show_parse_contract_and_ignore_added_fields() {
    let parsed: Item = serde_json::from_value(item()).unwrap();
    assert_eq!(parsed.target, Target::Audio);
    assert_eq!(parsed.position, 1.5);
    assert_eq!(parsed.stages["fetch"].attempts, 0);
    assert_eq!(parsed.stages["review"].engine.as_deref(), Some("claude"));
    assert_eq!(parsed.files["review"], None);
    for state in [
        "pending",
        "running",
        "done",
        "waiting_quota",
        "needs_pdf",
        "failed",
        "skipped",
    ] {
        let stage: Stage = serde_json::from_value(json!({"state": state, "future": 1})).unwrap();
        assert_eq!(stage.state, state);
    }
    let mut fixture = Fixture::new(
        json!({"item": item(), "runs": [{"run_id": "r1", "started_at": "before", "finished_at": null, "trigger": "app", "result": "ready"}]}),
    );
    let result = fixture.cli.show(&parsed.id).unwrap();
    assert_eq!(result.item, parsed);
    assert_eq!(result.runs.len(), 1);
    fixture.assert_args(&["show", "arxiv-2611.01234"]);
}

#[test]
fn status_parses_running_queue_usage_and_nulls() {
    let mut fixture = Fixture::new(json!({
        "home": "/tmp/home", "worker_version": "0.1.0",
        "running": {"run_id": "r1", "pid": 4242, "trigger": "app", "started_at": "now", "item": "paper", "stage": "review"},
        "queue": {"queued": 2, "in_progress": 1, "ready": 5, "blocked": 1, "failed": 0},
        "last_run": {"run_id": "r0", "finished_at": null, "exit_code": null, "trigger": "launchd"},
        "next_run_due_at": "later", "engines": {
            "claude": {"installed": true, "path": "/bin/claude", "remaining": {"five_hour_pct": 93.5, "weekly_pct": null, "new_window": 90}, "min_remaining_pct": 15, "available": true, "future": 1},
            "codex": {"installed": false, "path": null, "remaining": null, "min_remaining_pct": 15, "available": false}
        }, "warnings": ["usage unknown"], "future": "ignored"
    }));
    let status = fixture.cli.status().unwrap();
    assert_eq!(status.running.unwrap().pid, 4242);
    assert_eq!(status.last_run.unwrap().exit_code, None);
    assert_eq!(status.queue["queued"], 2);
    assert_eq!(status.next_run_due_at.as_deref(), Some("later"));
    assert_eq!(
        status.engines["claude"]
            .remaining
            .as_ref()
            .unwrap()
            .five_hour_pct,
        Some(93.5)
    );
    assert_eq!(
        status.engines["claude"]
            .remaining
            .as_ref()
            .unwrap()
            .weekly_pct,
        None
    );
    assert_eq!(status.engines["codex"].remaining, None);
    assert_eq!(status.warnings, ["usage unknown"]);
    fixture.assert_args(&["status"]);
}

#[test]
fn status_with_usage_passes_flag_and_reads_usage() {
    let mut fixture = Fixture::new(json!({
        "home": "/tmp/home", "worker_version": "0.1.0",
        "engines": {
            "claude": {"installed": true, "remaining": {"five_hour_pct": 93, "weekly_pct": 75}, "min_remaining_pct": 15, "available": true}
        }
    }));
    let status = fixture.cli.status_with_usage().unwrap();
    assert_eq!(
        status.engines["claude"].remaining,
        Some(Remaining {
            five_hour_pct: Some(93.0),
            weekly_pct: Some(75.0),
        })
    );
    fixture.assert_args(&["status", "--usage"]);
}

#[test]
fn process_passes_all_command_options_as_separate_arguments() {
    let mut list = Fixture::new(json!({"items": [item()], "total": 1}));
    assert_eq!(
        list.cli
            .list(&ListOptions {
                status: Some("queued".into()),
                target: Some(Target::Audio),
                limit: Some(3)
            })
            .unwrap()
            .len(),
        1
    );
    list.assert_args(&[
        "list", "--status", "queued", "--target", "audio", "--limit", "3",
    ]);
    let mut add = Fixture::new(json!({"items": [item()], "created": [true]}));
    let references = vec!["paper with spaces.pdf".into(), "--special.pdf".into()];
    assert_eq!(
        add.cli
            .add(
                &references,
                &AddOptions {
                    target: Some(Target::Script),
                    tier: Some(0),
                    note: Some("a note; $literal".into())
                }
            )
            .unwrap()
            .created,
        [true]
    );
    add.assert_args(&[
        "add",
        "--target",
        "script",
        "--tier",
        "0",
        "--note",
        "a note; $literal",
        "--",
        "paper with spaces.pdf",
        "--special.pdf",
    ]);
    let mut change = Fixture::new(json!({"item": item()}));
    for (position, args) in [
        (Move::Top, vec!["move", "paper", "--top"]),
        (
            Move::After("other".into()),
            vec!["move", "paper", "--after", "other"],
        ),
        (Move::Tier(2), vec!["move", "paper", "--tier", "2"]),
    ] {
        change.cli.move_item("paper", position).unwrap();
        change.assert_args(&args);
    }
    change.cli.set_target("paper", Target::Review).unwrap();
    change.assert_args(&["target", "paper", "review"]);
    change.cli.retry("paper", Some("fetch")).unwrap();
    change.assert_args(&["retry", "paper", "--stage", "fetch"]);
    change.cli.retry("paper", None).unwrap();
    change.assert_args(&["retry", "paper"]);
    let mut remove = Fixture::new(json!({"removed": "paper", "files_deleted": true}));
    assert!(remove.cli.remove("paper", true).unwrap().files_deleted);
    remove.assert_args(&["remove", "paper", "--delete-files"]);
    remove.cli.remove("paper", false).unwrap();
    remove.assert_args(&["remove", "paper"]);
    let mut stop = Fixture::new(json!({"stopped": false}));
    assert!(!stop.cli.stop().unwrap().stopped);
    stop.assert_args(&["stop"]);
    stop.cli.home = None;
    stop.cli.stop().unwrap();
    assert_eq!(
        fs::read_to_string(stop.directory.join("args")).unwrap(),
        "--json\nstop\n"
    );
}

#[test]
fn errors_preserve_exit_codes_partial_data_and_diagnostics() {
    for (exit, code) in [
        (1, "error"),
        (2, "usage"),
        (3, "not_found"),
        (4, "busy"),
        (5, "stopped"),
        (6, "partial"),
        (7, "needs_input"),
    ] {
        let mut fixture = Fixture::response(json!({"v": 1, "ok": false, "error": {"code": code, "message": "test"}, "data": {"items": [], "errors": [{"ref": "bad", "code": "error", "message": "bad"}]}}).to_string(), exit);
        match fixture.cli.status().unwrap_err() {
            Error::Command(failure) => {
                assert_eq!(failure.exit_code, Some(exit));
                assert_eq!(failure.error.unwrap().code, code);
                assert_eq!(failure.data.unwrap()["errors"][0]["ref"], "bad");
                assert_eq!(failure.stderr, "diagnostic");
            }
            error => panic!("Unexpected error: {error}"),
        }
    }
    let mut fixture = Fixture::response("not JSON".into(), 2);
    assert!(matches!(
        fixture.cli.stop(),
        Err(Error::Command(failure)) if failure.exit_code == Some(2) && failure.error.is_none()
    ));
}

#[test]
fn invalid_success_output_and_missing_binary_are_errors() {
    for response in [
        "not JSON",
        r#"{"v":1,"ok":true}"#,
        r#"{"v":2,"ok":true,"data":{"stopped":false}}"#,
        r#"{"v":1,"ok":false,"error":{"code":"busy","message":"bad"}}"#,
        r#"{"v":1,"ok":true,"data":{"stopped":"wrong type"}}"#,
    ] {
        let mut fixture = Fixture::response(response.into(), 0);
        assert!(fixture.cli.stop().is_err(), "{response}");
    }
    let mut fixture = Fixture::new(json!({"stopped": false}));
    fixture.cli.binary = fixture.directory.join("absent");
    assert!(matches!(fixture.cli.stop(), Err(Error::Io(_))));
}

#[test]
fn fake_records_calls_and_mutates_queue_without_touching_files() {
    let mut cli = FakeCli::default();
    let references = vec!["paper-a".into(), "paper-b".into(), "paper-c".into()];
    assert_eq!(
        cli.add(&references, &AddOptions::default())
            .unwrap()
            .created,
        [true, true, true]
    );
    let duplicate = cli
        .add(
            &references[..1],
            &AddOptions {
                target: Some(Target::Audio),
                ..AddOptions::default()
            },
        )
        .unwrap();
    assert_eq!(duplicate.created, [false]);
    assert_eq!(duplicate.items[0].target, Target::Audio);
    cli.add(
        &references[..1],
        &AddOptions {
            target: Some(Target::Review),
            ..AddOptions::default()
        },
    )
    .unwrap();
    assert_eq!(cli.show("paper-a").unwrap().item.target, Target::Audio);
    cli.move_item("paper-c", Move::Top).unwrap();
    cli.move_item("paper-b", Move::After("paper-c".into()))
        .unwrap();
    assert_eq!(
        cli.list(&ListOptions::default())
            .unwrap()
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["paper-c", "paper-b", "paper-a"]
    );
    cli.move_item("paper-b", Move::Tier(2)).unwrap();
    assert_eq!(
        cli.list(&ListOptions {
            limit: Some(1),
            ..ListOptions::default()
        })
        .unwrap()[0]
            .id,
        "paper-c"
    );
    cli.items[0].stages.get_mut("fetch").unwrap().state = "done".into();
    cli.items[0].stages.get_mut("review").unwrap().state = "done".into();
    assert_eq!(
        cli.set_target("paper-a", Target::Review).unwrap().status,
        "ready"
    );
    cli.items[0].stages.get_mut("review").unwrap().state = "failed".into();
    cli.items[0].stages.get_mut("review").unwrap().attempts = 2;
    let retried = cli.retry("paper-a", None).unwrap();
    assert_eq!(retried.stages["review"].state, "pending");
    assert_eq!(retried.stages["review"].attempts, 0);
    assert!(cli.retry("paper-a", Some("absent")).is_err());
    assert!(cli.show("absent").is_err());
    assert_eq!(cli.status().unwrap().queue["queued"], 2);
    assert_eq!(cli.remove("paper-b", false).unwrap().removed, "paper-b");
    assert_eq!(cli.items.len(), 2);
    assert!(!cli.stop().unwrap().stopped);
    assert_eq!(
        cli.calls.first(),
        Some(&Call::Add(references, AddOptions::default()))
    );
    assert_eq!(cli.calls.last(), Some(&Call::Stop));
}

#[test]
fn fake_busy_removal_and_stop_follow_running_state() {
    let mut cli = FakeCli::default();
    cli.items.push(serde_json::from_value(item()).unwrap());
    let id = cli.items[0].id.clone();
    cli.status.running = Some(Running {
        run_id: "r1".into(),
        pid: 42,
        trigger: "app".into(),
        started_at: "now".into(),
        item: Some(id.clone()),
        stage: Some("review".into()),
    });
    assert!(matches!(
        cli.remove(&id, true),
        Err(Error::Command(failure)) if failure.exit_code == Some(4)
    ));
    assert_eq!(cli.items.len(), 1);
    let stopped = cli.stop().unwrap();
    assert_eq!(stopped.pid, Some(42));
    assert!(stopped.stopped);
    assert_eq!(cli.items[0].stages["review"].state, "pending");
    assert!(cli.status().unwrap().running.is_none());
    assert!(cli.remove(&id, true).unwrap().files_deleted);
}

#[test]
fn existing_event_parser_covers_all_six_cli_events() {
    use papercast_service::event::{WorkerEvent, parse_line};
    for fields in [
        json!({"event": "started", "trigger": "app", "mode": "tick", "pid": 1}),
        json!({"event": "item", "item": "paper", "state": "started", "status": "queued"}),
        json!({"event": "stage", "item": "paper", "stage": "review", "state": "running", "engine": "codex", "model": "test", "fallback_used": false, "elapsed_s": 0.0}),
        json!({"event": "stopped", "reason": "usage_low", "engine": "codex", "remaining_pct": 12, "threshold_pct": 15, "resets_at": null}),
        json!({"event": "warning", "code": "usage_unknown", "message": "Unavailable"}),
        json!({"event": "finished", "exit_code": 0, "summary": {"items_started": 1, "stages_done": 0, "stages_failed": 0, "stopped": null}}),
    ] {
        let mut value = json!({"v": 1, "ts": "2026-12-06T00:00:00Z", "run_id": "r1", "future": 1});
        value
            .as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        let parsed = parse_line(&value.to_string()).unwrap();
        assert_eq!(parsed.run_id, "r1");
        assert!(!matches!(parsed.event, WorkerEvent::Unknown(_)), "{value}");
    }
}

#[test]
fn config_get_and_set_build_arguments_and_parse_both_shapes() {
    let mut one = Fixture::new(json!({"key": "ui.mode", "value": "dark"}));
    let got = one.cli.config_get(Some("ui.mode")).unwrap();
    assert_eq!(got["ui.mode"], json!("dark"));
    one.assert_args(&["config", "get", "ui.mode"]);

    let mut all = Fixture::new(json!({"config": {"items_per_tick": 2, "ui.mode": "dark"}}));
    let got = all.cli.config_get(None).unwrap();
    assert_eq!(got["items_per_tick"], json!(2));
    all.assert_args(&["config", "get"]);

    let mut set = Fixture::new(json!({"key": "ui.mode", "value": "light", "previous": "dark"}));
    set.cli.config_set("ui.mode", "light").unwrap();
    set.assert_args(&["config", "set", "ui.mode", "light"]);
}

#[test]
fn fake_config_round_trips_and_rejects_unknown_keys() {
    let mut cli = FakeCli::default();
    assert!(cli.config_get(Some("ui.mode")).is_err());
    cli.config_set("ui.mode", "dark").unwrap();
    assert_eq!(
        cli.config_get(Some("ui.mode")).unwrap()["ui.mode"],
        json!("dark")
    );
    assert_eq!(cli.config_get(None).unwrap().len(), 1);
    assert_eq!(cli.calls.last(), Some(&Call::ConfigGet(None)));
}

#[test]
fn item_parses_stage_models_and_defaults_missing_metadata() {
    let mut payload = item();
    payload["stages"]["script"] = json!({
        "state": "done",
        "engine": "codex",
        "model_used": "gpt-6.2-sol",
        "fallback_used": true,
        "models": {
            "script_writer": {
                "engine": "codex", "model": null, "model_used": "gpt-6.2-sol",
                "fallback_used": true
            },
            "script_editor": {"engine": "claude", "model": "sonnet"}
        }
    });
    let item: Item = serde_json::from_value(payload).unwrap();
    let script = &item.stages["script"];
    assert_eq!(script.model_used.as_deref(), Some("gpt-6.2-sol"));
    assert!(script.fallback_used);
    let writer = &script.models["script_writer"];
    assert_eq!(writer.engine.as_deref(), Some("codex"));
    assert_eq!(writer.model, None);
    assert_eq!(writer.model_used.as_deref(), Some("gpt-6.2-sol"));
    assert!(writer.fallback_used);
    let editor = &script.models["script_editor"];
    assert_eq!(editor.model.as_deref(), Some("sonnet"));
    assert_eq!(editor.model_used, None);
    assert!(!editor.fallback_used);

    let review = &item.stages["review"];
    assert_eq!(review.model.as_deref(), Some("test"));
    assert_eq!(review.model_used, None);
    assert!(!review.fallback_used);
    assert!(review.models.is_empty());
}

#[test]
fn engines_builds_arguments_and_parses_catalog() {
    let mut fixture = Fixture::new(json!({"engines": {
        "claude": {
            "installed": false, "default_model": null, "default_source": null,
            "models": ["opus", "sonnet", "haiku"], "model_prefixes": ["claude-"]
        },
        "codex": {
            "installed": true, "default_model": "gpt-6.2-sol", "default_source": "catalog",
            "models": ["gpt-6.2-sol"], "model_prefixes": []
        }
    }}));
    let engines = fixture.cli.engines().unwrap();
    fixture.assert_args(&["engines"]);
    let claude = &engines["claude"];
    assert!(!claude.installed);
    assert_eq!(claude.default_model, None);
    assert_eq!(claude.default_source, None);
    assert_eq!(claude.models, ["opus", "sonnet", "haiku"]);
    assert_eq!(claude.model_prefixes, ["claude-"]);
    let codex = &engines["codex"];
    assert!(codex.installed);
    assert_eq!(codex.default_model.as_deref(), Some("gpt-6.2-sol"));
    assert_eq!(codex.default_source.as_deref(), Some("catalog"));
    assert_eq!(codex.models, ["gpt-6.2-sol"]);
    assert!(codex.model_prefixes.is_empty());
}
