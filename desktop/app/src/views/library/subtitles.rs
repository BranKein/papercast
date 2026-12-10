use std::{fs, path::Path, time::Duration};

use gpui::{Div, FontWeight, HighlightStyle, StyledText, div, prelude::*};
use serde::Deserialize;

use crate::theme::{Colors, FS_2XL, FS_XL, R_SM, SP_2, SP_5};

#[derive(Deserialize)]
struct Script {
    title: String,
    lines: Vec<ScriptLine>,
    chapters: Vec<Chapter>,
}

#[derive(Deserialize)]
struct ScriptLine {
    speaker: Speaker,
    text: String,
}

#[derive(Deserialize)]
enum Speaker {
    A,
    B,
}

impl Speaker {
    fn name(&self) -> &'static str {
        match self {
            Self::A => "지윤",
            Self::B => "도현",
        }
    }
}

#[derive(Deserialize)]
struct Chapter {
    title: String,
    start_line: usize,
}

#[derive(Deserialize)]
struct Timings {
    version: u32,
    duration_s: f64,
    lines: Vec<LineTiming>,
}

#[derive(Deserialize)]
struct LineTiming {
    start_s: f64,
    end_s: f64,
}

fn current_line(timings: &[LineTiming], position: Duration) -> Option<usize> {
    let position_s = position.as_secs_f64();
    timings
        .partition_point(|line| line.start_s <= position_s)
        .checked_sub(1)
}

pub(super) struct SubtitleScript {
    script: Script,
    timings: Vec<LineTiming>,
}

impl SubtitleScript {
    pub(super) fn load(script: &Path, timings: Option<&Path>) -> Option<Self> {
        let timings = fs::read_to_string(timings?).ok()?;
        let script = fs::read_to_string(script.with_extension("json")).ok()?;
        Self::parse(&script, &timings)
    }

    fn parse(script: &str, timings: &str) -> Option<Self> {
        let script: Script = serde_json::from_str(script).ok()?;
        let timings: Timings = serde_json::from_str(timings).ok()?;
        if timings.version != 1
            || timings.duration_s < 0.0
            || timings.lines.len() != script.lines.len()
            || timings.lines.iter().any(|line| {
                line.start_s < 0.0 || line.end_s < line.start_s || line.end_s > timings.duration_s
            })
            || timings
                .lines
                .windows(2)
                .any(|pair| pair[0].end_s > pair[1].start_s)
            || script
                .chapters
                .iter()
                .any(|chapter| chapter.start_line >= script.lines.len())
            || script
                .chapters
                .windows(2)
                .any(|pair| pair[0].start_line >= pair[1].start_line)
        {
            return None;
        }
        Some(Self {
            script,
            timings: timings.lines,
        })
    }

    pub(super) fn render(&self, position: Duration, c: &Colors) -> Div {
        let current = current_line(&self.timings, position);
        let mut chapters = self.script.chapters.iter().peekable();
        let mut body = div().flex().flex_col().gap(SP_2).line_height(SP_5).child(
            div()
                .px(SP_2)
                .pt(SP_2)
                .text_size(FS_2XL)
                .font_weight(FontWeight::SEMIBOLD)
                .child(self.script.title.clone()),
        );

        for (index, line) in self.script.lines.iter().enumerate() {
            if let Some(chapter) = chapters.next_if(|chapter| chapter.start_line == index) {
                body = body.child(
                    div()
                        .px(SP_2)
                        .pt(SP_2)
                        .text_size(FS_XL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(chapter.title.clone()),
                );
            }
            let speaker = line.speaker.name();
            body = body.child(
                div()
                    .px(SP_2)
                    .rounded(R_SM)
                    .when(current == Some(index), |row| row.bg(c.selection))
                    .child(
                        StyledText::new(format!("{speaker}: {}", line.text)).with_highlights([(
                            0..speaker.len(),
                            HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                ..Default::default()
                            },
                        )]),
                    ),
            );
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = r#"{
        "title": "논문 제목",
        "lines": [
            {"speaker":"A", "text":"첫 문장", "tts_text":"첫 문장", "style":"neutral"},
            {"speaker":"B", "text":"둘째 문장", "tts_text":"둘째 문장", "style":"neutral"}
        ],
        "chapters": [{"title":"오프닝", "start_line":0}, {"title":"마무리", "start_line":1}]
    }"#;
    const TIMINGS: &str = r#"{
        "version": 1, "duration_s": 3.52,
        "lines": [{"start_s":0.5, "end_s":1.0}, {"start_s":2.0, "end_s":3.52}]
    }"#;

    #[test]
    fn selects_latest_line_that_has_started() {
        let script = SubtitleScript::parse(SCRIPT, TIMINGS).unwrap();
        for (millis, expected) in [
            (0, None),
            (499, None),
            (500, Some(0)),
            (1_500, Some(0)),
            (2_000, Some(1)),
            (4_000, Some(1)),
        ] {
            assert_eq!(
                current_line(&script.timings, Duration::from_millis(millis)),
                expected
            );
        }
        assert_eq!(current_line(&[], Duration::ZERO), None);
    }

    #[test]
    fn parses_script_chapters_and_speaker_names() {
        let subtitles = SubtitleScript::parse(SCRIPT, TIMINGS).unwrap();
        assert_eq!(subtitles.script.title, "논문 제목");
        assert_eq!(subtitles.script.chapters[1].start_line, 1);
        assert_eq!(subtitles.script.chapters[1].title, "마무리");
        assert_eq!(subtitles.script.lines[0].speaker.name(), "지윤");
        assert_eq!(subtitles.script.lines[1].speaker.name(), "도현");
        assert_eq!(subtitles.script.lines[1].text, "둘째 문장");
    }

    #[test]
    fn rejects_malformed_or_mismatched_files() {
        assert!(SubtitleScript::parse("{", TIMINGS).is_none());
        assert!(SubtitleScript::parse(SCRIPT, "{").is_none());
        assert!(
            SubtitleScript::parse(SCRIPT, r#"{"version":1,"duration_s":0.0,"lines":[]}"#).is_none()
        );
        assert!(SubtitleScript::parse(SCRIPT, &TIMINGS.replace("2.0", "0.1")).is_none());
    }

    #[test]
    fn quietly_skips_missing_timing_files() {
        let dir = std::env::temp_dir().join(format!("papercast-subtitles-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let script = dir.join("script.json");
        let timings = dir.join("timings.json");
        fs::write(&script, SCRIPT).unwrap();
        assert!(SubtitleScript::load(&script, None).is_none());
        assert!(SubtitleScript::load(&script, Some(&timings)).is_none());
        fs::write(&timings, TIMINGS).unwrap();
        assert!(SubtitleScript::load(&script, Some(&timings)).is_some());
        fs::remove_dir_all(dir).unwrap();
    }
}
