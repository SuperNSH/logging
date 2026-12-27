use std::{
    env,
    ffi::{CString, OsStr, c_char, c_int},
    path::{Path, PathBuf},
};

use crate::{error::LoggingError, options::Level};

pub(super) const LEGACY_IS_PRIVATE: bool = false;

unsafe extern "C" {
    fn syslog(priority: c_int, format: *const c_char, ...);
}

pub(super) fn resolve(directory: &str) -> Result<PathBuf, LoggingError> {
    Ok(PathBuf::from(directory))
}

pub(super) fn fallback_directory(program: &str) -> Option<PathBuf> {
    logs_dir(
        env::var_os("XDG_STATE_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
        program,
    )
}

pub(super) fn legacy_directory() -> Result<Option<PathBuf>, LoggingError> {
    Ok(Some(env::temp_dir().join("nsh-logging")))
}

fn logs_dir(
    xdg_state_home: Option<&OsStr>,
    home: Option<&OsStr>,
    program: &str,
) -> Option<PathBuf> {
    let state_home = match xdg_state_home
        .map(Path::new)
        .filter(|xdg| xdg.is_absolute())
    {
        Some(xdg) => xdg.to_path_buf(),
        None => Path::new(home.filter(|home| !home.is_empty())?).join(".local/state"),
    };
    Some(state_home.join(program).join("logs"))
}

pub(super) fn os_log(tag: &str, level: Level, message: &str) {
    let priority = match level {
        Level::Debug => 7,
        Level::Info => 6,
        Level::Warning => 4,
        Level::Error => 3,
    };
    let line = format!("{tag}: {message}").replace('\0', " ");
    let line = CString::new(line).unwrap_or_default();
    // SAFETY: the format takes exactly one NUL-terminated string, which outlives the call.
    unsafe { syslog(priority, c"%s".as_ptr(), line.as_ptr()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(xdg: Option<&str>, home: Option<&str>) -> Option<PathBuf> {
        logs_dir(xdg.map(OsStr::new), home.map(OsStr::new), "tool")
    }

    #[test]
    fn an_absolute_xdg_state_home_wins() {
        assert_eq!(
            dir(Some("/state"), Some("/home/u")),
            Some(PathBuf::from("/state/tool/logs"))
        );
    }

    #[test]
    fn an_unset_or_relative_xdg_state_home_falls_back_to_home() {
        for xdg in [None, Some(""), Some("relative/state")] {
            assert_eq!(
                dir(xdg, Some("/home/u")),
                Some(PathBuf::from("/home/u/.local/state/tool/logs"))
            );
        }
    }

    #[test]
    fn without_a_home_there_is_no_default_directory() {
        assert_eq!(dir(None, None), None);
        assert_eq!(
            dir(Some("/state"), None),
            Some(PathBuf::from("/state/tool/logs"))
        );
    }
}
