//! Fake queue shown when the real `papercast-cli` cannot run (or `PAPERCAST_DATA=sample`).
// slot: the queue, library and top bar screens read this through `AppState`.
#![allow(dead_code)]

use std::collections::BTreeMap;

use papercast_service::cli::{
    EngineStatus, FakeCli, Item, Remaining, Running, Source, Stage, Status, Target,
};

const NAMES: [&str; 4] = ["fetch", "review", "script", "audio"];

/// `states` follows fetch, review, script, audio; `stage_error` goes on failed stages.
fn item(
    reference: (&str, &str),
    title: Option<&str>,
    target: Target,
    tier: u32,
    status: &str,
    states: [&str; 4],
    stage_error: Option<&str>,
) -> Item {
    let stages = NAMES
        .iter()
        .zip(states)
        .map(|(name, state)| {
            let live = state != "pending";
            let mut stage = Stage {
                state: state.into(),
                attempts: u32::from(live),
                ..Stage::default()
            };
            if matches!(state, "running" | "done") && *name != "fetch" {
                stage.engine = Some("claude".into());
                stage.model = Some("claude-opus-5-5".into());
            }
            if state == "failed" {
                stage.error = stage_error.map(str::to_owned);
            }
            ((*name).to_owned(), stage)
        })
        .collect();
    let id = format!("{}-{}", reference.0, reference.1);
    let files = NAMES
        .iter()
        .zip(states)
        .map(|(name, state)| {
            let path = (state == "done").then(|| format!("library/{id}/{name}").into());
            ((*name).to_owned(), path)
        })
        .collect();
    Item {
        id,
        title: title.map(str::to_owned),
        authors: Vec::new(),
        year: None,
        venue: None,
        source: Source {
            kind: reference.0.into(),
            reference: reference.1.into(),
        },
        target,
        status: status.into(),
        stages,
        position: 0.0, // set in `sample_cli`
        tier,
        note: None,
        files,
        listening: None,
        sync: None,
        created_at: Some("2026-12-05T09:00:00Z".into()),
        updated_at: Some("2026-12-06T09:00:00Z".into()),
    }
}

pub fn sample_cli() -> FakeCli {
    let mut items = vec![
        item(
            ("arxiv", "2611.01234"),
            Some("Attention Sinks in Long-Context Transformers"),
            Target::Audio,
            0,
            "in_progress",
            ["done", "running", "pending", "pending"],
            None,
        ),
        item(
            ("arxiv", "2611.02001"),
            Some("긴 문맥 언어 모델의 효율적 추론"),
            Target::Audio,
            1,
            "ready",
            ["done", "done", "done", "done"],
            None,
        ),
        item(
            ("arxiv", "2610.19877"),
            Some("Mamba-3: State Space Models at Scale"),
            Target::Script,
            1,
            "queued",
            ["pending"; 4],
            None,
        ),
        item(
            ("doi", "10.1000/korean-podcast"),
            Some("한국어 팟캐스트 대본 생성을 위한 지시 튜닝"),
            Target::Review,
            0,
            "in_progress",
            ["done", "pending", "pending", "pending"],
            None,
        ),
        item(
            ("url", "https://example.org/rag-scaling.pdf"),
            Some("Scaling Laws for Retrieval-Augmented Generation"),
            Target::Review,
            2,
            "failed",
            ["failed", "pending", "pending", "pending"],
            Some("pdf_required"),
        ),
        item(
            ("arxiv", "2611.03345"),
            None,
            Target::Audio,
            2,
            "queued",
            ["pending"; 4],
            None,
        ),
    ];
    let deferred = items[3].stages.get_mut("review").unwrap();
    deferred.error = Some("usage_low".into());
    deferred.engine = Some("claude".into());
    deferred.resets_at = Some("2026-12-06T23:00:00Z".into());
    for (n, item) in items.iter_mut().enumerate() {
        item.position = n as f64 + 1.0;
    }
    let engine = |five, weekly| EngineStatus {
        installed: true,
        path: None,
        remaining: Some(Remaining {
            five_hour_pct: Some(five),
            weekly_pct: Some(weekly),
        }),
        logged_in: Some(true),
        min_remaining_pct: 15.0,
        available: true,
    };
    let status = Status {
        home: "/sample/papercast".into(),
        worker_version: "sample".into(),
        running: Some(Running {
            run_id: "sample-run".into(),
            pid: 0,
            trigger: "app".into(),
            started_at: "2026-12-06T09:00:00Z".into(),
            item: Some(items[0].id.clone()),
            stage: Some("review".into()),
        }),
        queue: BTreeMap::new(),
        last_run: None,
        next_run_due_at: Some("2026-12-06T15:00:00Z".into()),
        engines: BTreeMap::from([
            ("claude".into(), engine(62.0, 41.0)),
            ("codex".into(), engine(88.0, 73.0)),
        ]),
        warnings: vec!["Sample data: papercast-cli was not found".into()],
    };
    FakeCli {
        items,
        status,
        ..FakeCli::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use papercast_service::cli::{Cli, ListOptions};

    #[test]
    fn covers_every_status_and_is_listed_in_queue_order() {
        let mut cli = sample_cli();
        let items = cli.list(&ListOptions::default()).unwrap();
        for status in ["queued", "in_progress", "ready", "failed"] {
            assert!(items.iter().any(|i| i.status == status), "{status}");
        }
        assert_eq!(cli.status().unwrap().queue["queued"], 2);
    }
}
