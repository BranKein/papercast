//! Finds the worker without depending on the PATH inherited by a macOS app.
use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::fd::OwnedFd;
use std::os::unix::{ffi::OsStrExt, fs::PermissionsExt, net::UnixStream, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

const BINARY: &str = "papercast-cli";
const TIMEOUT: Duration = Duration::from_secs(5);
const SYSTEM_DIRS: &[&str] = &["/opt/homebrew/bin", "/usr/local/bin"];

#[derive(Debug, PartialEq, Eq)]
pub enum Discovery {
    Located { path: PathBuf },
    NotFound { tried: Vec<PathBuf> },
}

#[derive(Default, Deserialize, Serialize)]
pub struct AppConfig {
    pub cli_path: Option<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_home: Option<PathBuf>,
}

impl AppConfig {
    pub fn read(file: &Path) -> Self {
        fs::read(file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    pub fn write(&self, file: &Path) -> io::Result<()> {
        if self
            .cli_path
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected an absolute CLI path",
            ));
        }
        if self
            .data_home
            .as_ref()
            .is_some_and(|path| !path.is_absolute())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Expected an absolute data home path",
            ));
        }
        let dir = file.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(dir)?;
        let bytes = serde_json::to_vec(self)?;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let (temp_path, mut temp_file) = loop {
            let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = dir.join(format!(".app-{}-{sequence}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(file) => break (path, file),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        };
        let written = temp_file
            .write_all(&bytes)
            .and_then(|()| temp_file.sync_all());
        drop(temp_file);
        let result = written.and_then(|()| fs::rename(&temp_path, file));
        if result.is_err() {
            let _ = fs::remove_file(temp_path);
        }
        result
    }
}

#[derive(Default)]
pub struct SearchPaths {
    pub home: Option<PathBuf>,
    pub override_path: Option<PathBuf>,
    pub shell: Option<PathBuf>,
    pub path: Option<std::ffi::OsString>,
}

impl SearchPaths {
    pub fn from_env() -> Self {
        Self {
            home: std::env::var_os("HOME")
                .filter(|value| !value.is_empty())
                .map(Into::into),
            override_path: std::env::var_os("PAPERCAST_CLI")
                .filter(|value| !value.is_empty())
                .map(Into::into),
            shell: std::env::var_os("SHELL")
                .filter(|value| !value.is_empty())
                .map(Into::into),
            path: std::env::var_os("PATH"),
        }
    }

    pub fn locate(&self, config: &AppConfig) -> Discovery {
        self.locate_in(config, SYSTEM_DIRS)
    }

    fn locate_in(&self, config: &AppConfig, system_dirs: &[&str]) -> Discovery {
        let override_candidates = self.override_path.iter().flat_map(|path| {
            if !path.as_os_str().as_encoded_bytes().contains(&b'/') {
                path_candidates(self.path.as_deref(), path).collect()
            } else {
                vec![path.clone()]
            }
        });
        let candidates = config
            .cli_path
            .iter()
            .filter(|path| path.is_absolute())
            .cloned()
            .chain(override_candidates)
            .chain(
                self.home
                    .iter()
                    .map(|home| home.join(".local/bin").join(BINARY)),
            )
            .chain(system_dirs.iter().map(|dir| Path::new(dir).join(BINARY)))
            .chain(
                std::iter::once_with(|| {
                    let shell = self.shell.as_deref()?;
                    login_output(shell, "command -v papercast-cli").map(PathBuf::from)
                })
                .flatten()
                .filter(|path| path.is_absolute()),
            )
            .chain(path_candidates(self.path.as_deref(), Path::new(BINARY)));

        let mut tried = Vec::new();
        for path in candidates {
            let path = std::path::absolute(&path).unwrap_or(path);
            if tried.contains(&path) {
                continue;
            }
            if is_usable(&path) {
                return Discovery::Located { path };
            }
            tried.push(path);
        }
        Discovery::NotFound { tried }
    }
}

fn path_candidates<'a>(
    path: Option<&'a OsStr>,
    name: &'a Path,
) -> impl Iterator<Item = PathBuf> + 'a {
    path.into_iter()
        .flat_map(std::env::split_paths)
        .map(move |dir| dir.join(name))
}

pub fn is_usable(path: &Path) -> bool {
    path.is_absolute()
        && fs::metadata(path)
            .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
        && run(
            Command::new(path).arg("--help").stdout(Stdio::null()),
            TIMEOUT,
        )
        .is_some_and(|status| status.success())
}

/// PATH for programs the worker starts (claude, codex): a Finder launch only has the system
/// directories, so add the usual install places and what a login shell would see.
impl SearchPaths {
    pub fn tool_path(&self) -> std::ffi::OsString {
        let login = self
            .shell
            .as_deref()
            .and_then(|shell| login_output(shell, r#"printf '%s\n' "$PATH""#));
        let mut dirs: Vec<PathBuf> = self.path.iter().flat_map(std::env::split_paths).collect();
        dirs.extend(self.home.iter().map(|home| home.join(".local/bin")));
        dirs.extend(SYSTEM_DIRS.iter().map(PathBuf::from));
        dirs.extend(login.iter().flat_map(std::env::split_paths));
        let mut seen = Vec::new();
        dirs.retain(|dir| {
            dir.is_absolute() && !seen.contains(dir) && {
                seen.push(dir.clone());
                true
            }
        });
        std::env::join_paths(dirs).unwrap_or_default()
    }
}

/// Last line `script` prints in a login shell (profile scripts may print before it).
fn login_output(shell: &Path, script: &str) -> Option<String> {
    let (reader, writer) = UnixStream::pair().ok()?;
    reader.set_nonblocking(true).ok()?;
    let mut command = Command::new(shell);
    command.args(["-lc", script]).stdout(OwnedFd::from(writer));
    // Close our copy of the writer before reading the child's output.
    let status = run(&mut command, TIMEOUT);
    drop(command);
    status.filter(ExitStatus::success)?;
    let mut output = Vec::new();
    if let Err(error) = reader.take(64 * 1024).read_to_end(&mut output)
        && error.kind() != io::ErrorKind::WouldBlock
    {
        return None;
    }
    let last = output
        .strip_suffix(b"\n")
        .unwrap_or(&output)
        .rsplit(|byte| *byte == b'\n')
        .next()?;
    Some(OsStr::from_bytes(last).to_string_lossy().into_owned())
}

fn run(command: &mut Command, timeout: Duration) -> Option<ExitStatus> {
    let mut child = command
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    wait(&mut child, timeout)
}

fn wait(child: &mut Child, timeout: Duration) -> Option<ExitStatus> {
    let deadline = Instant::now() + timeout;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => break,
        }
    }
    // The shell can launch helpers that would otherwise survive its timeout.
    unsafe { libc::killpg(child.id() as libc::pid_t, libc::SIGKILL) };
    let _ = child.wait();
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn tool_path_keeps_the_given_path_and_adds_the_usual_install_dirs_once() {
        let paths = SearchPaths {
            home: Some("/Users/me".into()),
            path: Some("/usr/bin:/opt/homebrew/bin:/usr/bin:relative".into()),
            ..SearchPaths::default()
        };
        assert_eq!(
            paths.tool_path(),
            std::ffi::OsString::from(
                "/usr/bin:/opt/homebrew/bin:/Users/me/.local/bin:/usr/local/bin"
            )
        );
    }

    use super::*;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "papercast-locate-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }

        fn script(&self, name: &str, body: &str, mode: u32) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn searches_config_override_known_paths_login_shell_then_current_path() {
        let temp = TempDir::new();
        let config_cli = temp.script("configured", "exit 0", 0o700);
        let override_cli = temp.script("overridden", "exit 0", 0o700);
        let local = temp.script(".local/bin/papercast-cli", "exit 0", 0o700);
        let brew = temp.script("homebrew/papercast-cli", "exit 0", 0o700);
        let usr = temp.script("usr/papercast-cli", "exit 0", 0o700);
        let login = temp.script("login bin/papercast-cli", "exit 0", 0o700);
        let current = temp.script("current/papercast-cli", "exit 0", 0o700);
        let shell = temp.script(
            "shell",
            r#"test "$*" = "-lc command -v papercast-cli" || exit 1
printf '%s\n' "${0%/*}/login bin/papercast-cli""#,
            0o700,
        );
        let config = AppConfig {
            cli_path: Some(config_cli.clone()),
            ..AppConfig::default()
        };
        let paths = SearchPaths {
            home: Some(temp.0.clone()),
            override_path: Some(override_cli.clone()),
            shell: Some(shell),
            path: Some(current.parent().unwrap().as_os_str().to_owned()),
        };
        let dirs = [
            brew.parent().unwrap().to_str().unwrap(),
            usr.parent().unwrap().to_str().unwrap(),
        ];
        for expected in [
            &config_cli,
            &override_cli,
            &local,
            &brew,
            &usr,
            &login,
            &current,
        ] {
            assert_eq!(
                paths.locate_in(&config, &dirs),
                Discovery::Located {
                    path: expected.clone()
                }
            );
            fs::remove_file(expected).unwrap();
        }
        assert_eq!(
            paths.locate_in(&config, &dirs),
            Discovery::NotFound {
                tried: vec![config_cli, override_cli, local, brew, usr, login, current],
            }
        );
    }

    #[test]
    fn skips_non_executable_files_and_failed_probes() {
        let temp = TempDir::new();
        let non_executable = temp.script("configured", "exit 0", 0o600);
        let failed_probe = temp.script("override", "exit 2", 0o700);
        let local = temp.script(".local/bin/papercast-cli", "test \"$1\" = --help", 0o700);
        let config = AppConfig {
            cli_path: Some(non_executable),
            ..AppConfig::default()
        };
        let paths = SearchPaths {
            home: Some(temp.0.clone()),
            override_path: Some(failed_probe),
            ..SearchPaths::default()
        };
        assert_eq!(
            paths.locate_in(&config, &[]),
            Discovery::Located { path: local }
        );
    }

    #[test]
    fn command_timeout_stops_the_child() {
        assert!(
            run(
                Command::new("/bin/sh").args(["-c", "while :; do :; done"]),
                Duration::from_millis(30)
            )
            .is_none()
        );
    }

    #[test]
    fn config_reads_missing_or_invalid_json_as_empty_and_replaces_atomically() {
        let temp = TempDir::new();
        let file = temp.0.join("config/app.json");
        assert_eq!(AppConfig::read(&file).cli_path, None);
        AppConfig::default().write(&file).unwrap();
        fs::write(&file, b"{broken").unwrap();
        assert_eq!(AppConfig::read(&file).cli_path, None);

        let mut original = fs::File::open(&file).unwrap();
        let config = AppConfig {
            cli_path: Some(temp.0.join("a path/papercast-cli")),
            ..AppConfig::default()
        };
        config.write(&file).unwrap();
        assert_eq!(AppConfig::read(&file).cli_path, config.cli_path);
        let mut old_bytes = Vec::new();
        original.read_to_end(&mut old_bytes).unwrap();
        assert_eq!(old_bytes, b"{broken");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
    }

    #[test]
    fn updates_preserve_the_other_field_in_legacy_and_current_configs() {
        let temp = TempDir::new();
        let file = temp.0.join("app.json");
        fs::write(&file, r#"{"cli_path":"/old/cli"}"#).unwrap();
        let mut config = AppConfig::read(&file);
        assert_eq!(config.cli_path.as_deref(), Some(Path::new("/old/cli")));
        assert_eq!(config.data_home, None);

        config.data_home = Some(temp.0.join("data"));
        config.write(&file).unwrap();
        let mut config = AppConfig::read(&file);
        assert_eq!(config.cli_path.as_deref(), Some(Path::new("/old/cli")));
        config.cli_path = Some(temp.0.join("new-cli"));
        config.write(&file).unwrap();
        let mut config = AppConfig::read(&file);
        assert_eq!(config.data_home, Some(temp.0.join("data")));
        config.data_home = None;
        config.write(&file).unwrap();
        let reset = AppConfig::read(&file);
        assert_eq!(reset.cli_path, config.cli_path);
        assert_eq!(reset.data_home, None);
    }

    #[test]
    fn rejects_relative_paths_without_replacing_the_file() {
        let temp = TempDir::new();
        let file = temp.0.join("app.json");
        AppConfig::default().write(&file).unwrap();
        let before = fs::read(&file).unwrap();
        for config in [
            AppConfig {
                cli_path: Some("cli".into()),
                ..AppConfig::default()
            },
            AppConfig {
                data_home: Some("data".into()),
                ..AppConfig::default()
            },
        ] {
            assert_eq!(
                config.write(&file).unwrap_err().kind(),
                io::ErrorKind::InvalidInput
            );
            assert_eq!(fs::read(&file).unwrap(), before);
        }
    }
}
