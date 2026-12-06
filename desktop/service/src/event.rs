use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct EventLine {
    pub run_id: String,
    pub ts: String,
    pub event: WorkerEvent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum WorkerEvent {
    Started {
        trigger: String,
        mode: String,
        pid: u32,
    },
    Item {
        item: String,
        state: String,
        status: String,
    },
    Stage {
        item: String,
        stage: String,
        state: String,
        pct: Option<u8>,
        engine: Option<String>,
        model: Option<String>,
        fallback_used: bool,
        elapsed_s: f64,
    },
    Stopped {
        reason: String,
        engine: String,
        remaining_pct: Option<f64>,
        threshold_pct: Option<u8>,
        resets_at: Option<String>,
    },
    Warning {
        code: String,
        message: String,
    },
    Finished {
        exit_code: i32,
        summary: Value,
    },
    Unknown(Value),
}

/// Preserves valid JSON with an unrecognized event or malformed fields as `Unknown`.
pub fn parse_line(line: &str) -> Option<EventLine> {
    let value: Value = serde_json::from_str(line).ok()?;
    let run_id = value["run_id"].as_str();
    let ts = value["ts"].as_str();
    let event = if run_id.is_some() && ts.is_some() && value["v"].is_u64() {
        parse_event(&value)
    } else {
        None
    };

    Some(EventLine {
        run_id: run_id.unwrap_or_default().into(),
        ts: ts.unwrap_or_default().into(),
        event: event.unwrap_or(WorkerEvent::Unknown(value)),
    })
}

fn parse_event(value: &Value) -> Option<WorkerEvent> {
    let string = |key| value[key].as_str().map(str::to_owned);
    // The worker omits optional fields on some events (e.g. a stage that has just started).
    let nullable_string = |key| match value.get(key) {
        None => Some(None),
        Some(field) => nullable(field, |field| field.as_str().map(str::to_owned)),
    };
    let percent = |field: &Value| u8::try_from(field.as_u64()?).ok();

    Some(match value["event"].as_str()? {
        "started" => WorkerEvent::Started {
            trigger: string("trigger")?,
            mode: string("mode")?,
            pid: u32::try_from(value["pid"].as_u64()?).ok()?,
        },
        "item" => WorkerEvent::Item {
            item: string("item")?,
            state: string("state")?,
            status: string("status").unwrap_or_default(),
        },
        "stage" => WorkerEvent::Stage {
            item: string("item")?,
            stage: string("stage")?,
            state: string("state")?,
            pct: if value.get("pct").is_none() {
                None
            } else {
                nullable(&value["pct"], percent)?
            },
            engine: nullable_string("engine")?,
            model: nullable_string("model")?,
            fallback_used: value["fallback_used"].as_bool().unwrap_or(false),
            elapsed_s: value["elapsed_s"].as_f64().unwrap_or(0.0),
        },
        "stopped" => WorkerEvent::Stopped {
            reason: string("reason")?,
            engine: string("engine")?,
            remaining_pct: nullable(value.get("remaining_pct")?, Value::as_f64)?,
            threshold_pct: nullable(value.get("threshold_pct")?, percent)?,
            resets_at: nullable_string("resets_at")?,
        },
        "warning" => WorkerEvent::Warning {
            code: string("code")?,
            message: string("message")?,
        },
        "finished" => WorkerEvent::Finished {
            exit_code: i32::try_from(value["exit_code"].as_i64()?).ok()?,
            summary: value.get("summary")?.clone(),
        },
        _ => return None,
    })
}

fn nullable<T>(value: &Value, parse: impl FnOnce(&Value) -> Option<T>) -> Option<Option<T>> {
    if value.is_null() {
        Some(None)
    } else {
        parse(value).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(fields: Value) -> EventLine {
        let mut line = json!({"v": 1, "ts": "2026-12-06T00:00:00Z", "run_id": "test"});
        line.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        parse_line(&line.to_string()).unwrap()
    }

    #[test]
    fn worker_events_without_optional_fields_still_parse() {
        let item = event(json!({"event": "item", "item": "paper", "state": "started"}));
        assert!(matches!(
            item.event,
            WorkerEvent::Item { ref status, .. } if status.is_empty()
        ));
        let stage = event(json!({
            "event": "stage", "item": "paper", "stage": "review", "state": "running"
        }));
        assert!(matches!(
            stage.event,
            WorkerEvent::Stage {
                pct: None,
                engine: None,
                fallback_used: false,
                ..
            }
        ));
    }

    #[test]
    fn stage_does_not_require_progress() {
        let line = event(json!({
            "event": "stage", "item": "paper", "stage": "fetch", "state": "running",
            "engine": null, "model": null, "fallback_used": false, "elapsed_s": 0.5
        }));
        assert_eq!(line.run_id, "test");
        assert_eq!(line.ts, "2026-12-06T00:00:00Z");
        assert!(matches!(line.event, WorkerEvent::Stage { pct: None, .. }));
    }

    #[test]
    fn stopped_accepts_fractional_usage_and_unknown_reset() {
        let line = event(json!({
            "event": "stopped", "reason": "usage_low", "engine": "test",
            "remaining_pct": 12.5, "threshold_pct": 20, "resets_at": null
        }));
        assert!(matches!(
            line.event,
            WorkerEvent::Stopped {
                remaining_pct: Some(12.5),
                threshold_pct: Some(20),
                resets_at: None,
                ..
            }
        ));
    }

    #[test]
    fn invalid_and_unknown_lines_are_distinct() {
        assert!(parse_line(" \n").is_none());
        assert!(parse_line("starting...").is_none());
        for fields in [
            json!({"event": "new_event"}),
            json!({"event": "item", "item": "paper"}),
            json!({"event": "warning", "message": "test", "code": "test", "run_id": null}),
        ] {
            assert!(matches!(event(fields).event, WorkerEvent::Unknown(_)));
        }
        assert!(matches!(
            parse_line("42").unwrap().event,
            WorkerEvent::Unknown(_)
        ));
    }
}
