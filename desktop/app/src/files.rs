//! What the UI reads from disk and asks the system for: document text, file picks and
//! showing a folder in Finder. The installed app reads the disk and asks the system. Another
//! front end (the design mockup) installs `Files` with in-memory answers, so neither is
//! reached.
use std::{
    fs,
    future::Future,
    io,
    path::{Path, PathBuf},
    pin::Pin,
    sync::Arc,
};

use gpui::{App, Global, PathPromptOptions};

/// Reads a whole text file (reviews, scripts, timings). Runs on a background thread.
pub type ReadText = Arc<dyn Fn(&Path) -> io::Result<String> + Send + Sync>;

/// Answers a file dialog right away.
pub type PickPaths = Arc<dyn Fn(&PathPromptOptions) -> Picked>;

/// Shows a folder (the data folder) in Finder.
pub type OpenFolder = Arc<dyn Fn(&Path) -> io::Result<()>>;

/// What a file dialog gave back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Picked {
    Paths(Vec<PathBuf>),
    Cancelled,
    /// The dialog could not be opened.
    Failed,
}

impl Picked {
    /// The system dialog's answer.
    pub(crate) fn from_dialog<E1, E2>(
        answer: Result<Result<Option<Vec<PathBuf>>, E1>, E2>,
    ) -> Self {
        match answer {
            Ok(Ok(Some(paths))) => Self::Paths(paths),
            Ok(Ok(None)) => Self::Cancelled,
            _ => Self::Failed,
        }
    }
}

/// File reads and file dialogs for a front end that must not touch the disk or the system.
#[derive(Clone)]
pub struct Files {
    pub read_text: ReadText,
    pub pick_paths: PickPaths,
    pub open_folder: OpenFolder,
}

impl Global for Files {}

/// The reader to hand to a background read: the installed one, or the disk.
pub(crate) fn reader(cx: &App) -> ReadText {
    cx.try_global::<Files>().map_or_else(
        || Arc::new(|path: &Path| fs::read_to_string(path)) as ReadText,
        |files| files.read_text.clone(),
    )
}

/// The installed dialog answer, or `None` for the system dialog.
pub(crate) fn picker(cx: &App) -> Option<PickPaths> {
    cx.try_global::<Files>()
        .map(|files| files.pick_paths.clone())
}

/// The installed Finder stand-in, or `None` for Finder.
pub(crate) fn folder_opener(cx: &App) -> Option<OpenFolder> {
    cx.try_global::<Files>()
        .map(|files| files.open_folder.clone())
}

/// A file dialog's answer: right away (an installed picker, or an isolated state), or later
/// from the system dialog.
pub(crate) enum Prompt {
    Ready(Picked),
    Dialog(Pin<Box<dyn Future<Output = Picked>>>),
}

/// Asks for a file or folder. An installed picker answers; an isolated state without one never
/// opens the system dialog and counts as cancelled; otherwise the system dialog opens.
pub(crate) fn prompt(cx: &App, isolated: bool, options: PathPromptOptions) -> Prompt {
    if let Some(pick) = picker(cx) {
        return Prompt::Ready(pick(&options));
    }
    if isolated {
        return Prompt::Ready(Picked::Cancelled);
    }
    let answer = cx.prompt_for_paths(options);
    Prompt::Dialog(Box::pin(async move { Picked::from_dialog(answer.await) }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The system file dialog opens from `prompt` only, so an isolated or memory state, which
    /// `prompt` answers without it, cannot reach it from a screen. (No window is built here:
    /// the check reads the sources.)
    #[test]
    fn only_prompt_opens_the_system_file_dialog() {
        // Split so this test does not match itself.
        let call = ["prompt_for_", "paths("].concat();
        let sources: [(&str, &str); 4] = [
            ("areas/cli_guide.rs", include_str!("areas/cli_guide.rs")),
            ("views/settings.rs", include_str!("views/settings.rs")),
            (
                "views/library/import.rs",
                include_str!("views/library/import.rs"),
            ),
            ("files.rs", include_str!("files.rs")),
        ];
        for (file, source) in sources {
            let count = source.matches(&call).count();
            assert_eq!(count, usize::from(file == "files.rs"), "{file}: {count}");
        }
        assert!(include_str!("files.rs").contains("if isolated {"));
    }

    #[test]
    fn a_dialog_answer_maps_to_picked() {
        let path = PathBuf::from("a.pdf");
        assert_eq!(
            Picked::from_dialog::<(), ()>(Ok(Ok(Some(vec![path.clone()])))),
            Picked::Paths(vec![path])
        );
        assert_eq!(
            Picked::from_dialog::<(), ()>(Ok(Ok(None))),
            Picked::Cancelled
        );
        assert_eq!(Picked::from_dialog::<(), ()>(Err(())), Picked::Failed);
    }
}
