use std::{io, path::Path, time::Duration};

use gpui::{Div, FontWeight, HighlightStyle, StyledText, div, prelude::*, px, relative};
use serde::Deserialize;

use crate::{
    settings::SubtitleStyle,
    theme::{Colors, FS_2XL, FS_SM, FS_XL, R_LG, R_SM, SP_1, SP_2, SP_3, SP_5},
};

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
    timings: Option<Vec<LineTiming>>,
}

impl SubtitleScript {
    pub(super) fn load(
        read: &dyn Fn(&Path) -> io::Result<String>,
        script: &Path,
        timings: Option<&Path>,
    ) -> Option<Self> {
        let timings = timings.and_then(|path| read(path).ok());
        let script = read(&script.with_extension("json")).ok()?;
        Self::parse(&script, timings.as_deref())
    }

    pub(super) fn has_timings(&self) -> bool {
        self.timings.is_some()
    }

    fn parse_timings(timings: &str, line_count: usize) -> Option<Vec<LineTiming>> {
        let timings: Timings = serde_json::from_str(timings).ok()?;
        if timings.version != 1
            || timings.duration_s < 0.0
            || timings.lines.len() != line_count
            || timings.lines.iter().any(|line| {
                line.start_s < 0.0 || line.end_s < line.start_s || line.end_s > timings.duration_s
            })
            || timings
                .lines
                .windows(2)
                .any(|pair| pair[0].end_s > pair[1].start_s)
        {
            return None;
        }
        Some(timings.lines)
    }

    fn parse(script: &str, timings: Option<&str>) -> Option<Self> {
        let script: Script = serde_json::from_str(script).ok()?;
        if script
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
        let timings = timings.and_then(|text| Self::parse_timings(text, script.lines.len()));
        Some(Self { script, timings })
    }

    pub(super) fn render(
        &self,
        position: Option<Duration>,
        style: SubtitleStyle,
        c: &Colors,
    ) -> Div {
        let current =
            position.and_then(|position| current_line(self.timings.as_deref()?, position));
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
                body = body.child(match style {
                    SubtitleStyle::List => div()
                        .px(SP_2)
                        .pt(SP_2)
                        .text_size(FS_XL)
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(chapter.title.clone()),
                    SubtitleStyle::Chat => {
                        let rule = || div().flex_1().h(px(1.)).bg(c.line);
                        div()
                            .flex()
                            .items_center()
                            .gap(SP_3)
                            .pt(SP_3)
                            .child(rule())
                            .child(
                                div()
                                    .max_w(relative(0.8))
                                    .text_center()
                                    .text_size(FS_SM)
                                    .text_color(c.text_2)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(chapter.title.clone()),
                            )
                            .child(rule())
                    }
                });
            }
            let speaker = line.speaker.name();
            let active = current == Some(index);
            body = body.child(match style {
                SubtitleStyle::List => div()
                    .px(SP_2)
                    .rounded(R_SM)
                    .when(active, |row| row.bg(c.selection))
                    .child(
                        StyledText::new(format!("{speaker}: {}", line.text)).with_highlights([(
                            0..speaker.len(),
                            HighlightStyle {
                                font_weight: Some(FontWeight::BOLD),
                                ..Default::default()
                            },
                        )]),
                    ),
                SubtitleStyle::Chat => div()
                    .flex()
                    .flex_col()
                    .gap(SP_1)
                    .when(matches!(line.speaker, Speaker::A), |row| row.items_start())
                    .when(matches!(line.speaker, Speaker::B), |row| row.items_end())
                    .child(
                        div()
                            .px(SP_2)
                            .text_size(FS_SM)
                            .text_color(c.text_2)
                            .child(speaker),
                    )
                    .child(
                        div()
                            .max_w(relative(0.85))
                            .px(SP_3)
                            .py(SP_2)
                            .rounded(R_LG)
                            .border_1()
                            .border_color(if active { c.accent } else { c.line })
                            .bg(if active { c.selection } else { c.side })
                            .child(line.text.clone()),
                    ),
            });
        }
        body
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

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
        let script = SubtitleScript::parse(SCRIPT, Some(TIMINGS)).unwrap();
        let timings = script.timings.as_deref().unwrap();
        for (millis, expected) in [
            (0, None),
            (499, None),
            (500, Some(0)),
            (1_500, Some(0)),
            (2_000, Some(1)),
            (4_000, Some(1)),
        ] {
            assert_eq!(
                current_line(timings, Duration::from_millis(millis)),
                expected
            );
        }
        assert_eq!(current_line(&[], Duration::ZERO), None);
    }

    #[test]
    fn parses_script_chapters_and_speaker_names() {
        let subtitles = SubtitleScript::parse(SCRIPT, Some(TIMINGS)).unwrap();
        assert_eq!(subtitles.script.title, "논문 제목");
        assert_eq!(subtitles.script.chapters[1].start_line, 1);
        assert_eq!(subtitles.script.chapters[1].title, "마무리");
        assert_eq!(subtitles.script.lines[0].speaker.name(), "지윤");
        assert_eq!(subtitles.script.lines[1].speaker.name(), "도현");
        assert_eq!(subtitles.script.lines[1].text, "둘째 문장");
    }

    #[test]
    fn rejects_malformed_script_and_ignores_invalid_timings() {
        assert!(SubtitleScript::parse("{", Some(TIMINGS)).is_none());
        for invalid in [
            "{",
            r#"{"version":1,"duration_s":0.0,"lines":[]}"#,
            &TIMINGS.replace("2.0", "0.1"),
        ] {
            let script = SubtitleScript::parse(SCRIPT, Some(invalid)).unwrap();
            assert!(!script.has_timings());
        }
    }

    #[test]
    fn builds_both_styles_with_and_without_playback() {
        use crate::theme::{Palette, Scheme};

        let script = SubtitleScript::parse(SCRIPT, Some(TIMINGS)).unwrap();
        let colors = Colors::of(Palette::Ink, Scheme::Light);
        for style in [SubtitleStyle::List, SubtitleStyle::Chat] {
            for position in [None, Some(Duration::from_secs(2))] {
                script.render(position, style, colors);
            }
        }
    }

    #[test]
    fn loads_script_with_optional_timing_file() {
        let dir = std::env::temp_dir().join(format!("papercast-subtitles-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let script = dir.join("script.json");
        let timings = dir.join("timings.json");
        fs::write(&script, SCRIPT).unwrap();
        let disk = |path: &Path| fs::read_to_string(path);
        assert!(
            !SubtitleScript::load(&disk, &script, None)
                .unwrap()
                .has_timings()
        );
        assert!(
            !SubtitleScript::load(&disk, &script, Some(&timings))
                .unwrap()
                .has_timings()
        );
        fs::write(&timings, TIMINGS).unwrap();
        assert!(
            SubtitleScript::load(&disk, &script, Some(&timings))
                .unwrap()
                .has_timings()
        );
        fs::remove_dir_all(dir).unwrap();
    }
}
