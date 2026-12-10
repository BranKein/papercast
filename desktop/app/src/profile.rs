//! Development builds keep their own data so a `cargo run` never touches the installed app's.
use std::path::{Path, PathBuf};

/// Debug builds (`cargo run`) use the `-dev` folders; release builds (the installed app) do not.
const SUFFIX: &str = if cfg!(debug_assertions) { "-dev" } else { "" };

const SUPPORT: &str = "Library/Application Support";

/// Folder for the app's own files (`app.json`, `playback.json`).
pub fn app_dir(home: &Path) -> PathBuf {
    home.join(SUPPORT).join(format!("PapercastApp{SUFFIX}"))
}

/// Default worker data folder when neither `app.json` nor `PAPERCAST_HOME` names one.
/// `None` leaves the choice to the worker, whose default is the real `Papercast` folder.
pub fn default_data_home(home: Option<&Path>) -> Option<PathBuf> {
    if SUFFIX.is_empty() {
        return None;
    }
    Some(home?.join(SUPPORT).join(format!("Papercast{SUFFIX}")))
}

/// Small marker for places where two running copies could be confused.
pub const fn is_dev() -> bool {
    !SUFFIX.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_builds_use_dev_folders_and_leave_the_real_ones_alone() {
        let home = Path::new("/Users/me");
        assert!(is_dev());
        assert_eq!(
            app_dir(home),
            Path::new("/Users/me/Library/Application Support/PapercastApp-dev")
        );
        assert_eq!(
            default_data_home(Some(home)),
            Some("/Users/me/Library/Application Support/Papercast-dev".into())
        );
        assert_eq!(default_data_home(None), None);
    }
}
