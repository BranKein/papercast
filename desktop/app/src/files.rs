//! What the UI reads from disk and asks the system for: document text and file picks. The
//! installed app reads the disk and opens the system dialog. Another front end (the design
//! mockup) installs `Files` with in-memory answers, so neither is reached.
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Global, PathPromptOptions};

/// Reads a whole text file (reviews, scripts, timings). Runs on a background thread.
pub type ReadText = Arc<dyn Fn(&Path) -> io::Result<String> + Send + Sync>;

/// Answers a file dialog right away.
pub type PickPaths = Arc<dyn Fn(&PathPromptOptions) -> Picked>;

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
