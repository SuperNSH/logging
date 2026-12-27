use std::{
    env,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use crate::{error::LoggingError, options::Level};

pub(super) const LEGACY_IS_PRIVATE: bool = false;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OutputDebugStringW(text: *const u16);
}

pub(super) fn resolve(directory: &str) -> Result<PathBuf, LoggingError> {
    Ok(PathBuf::from(directory))
}

pub(super) fn fallback_directory(program: &str) -> Option<PathBuf> {
    logs_dir(
        env::var_os("LOCALAPPDATA").as_deref(),
        env::var_os("USERPROFILE").as_deref(),
        program,
    )
}

pub(super) fn legacy_directory() -> Result<Option<PathBuf>, LoggingError> {
    Ok(Some(env::temp_dir().join("nsh-logging")))
}

fn logs_dir(
    local_app_data: Option<&OsStr>,
    profile: Option<&OsStr>,
    program: &str,
) -> Option<PathBuf> {
    let root = match local_app_data.filter(|data| !data.is_empty()) {
        Some(data) => PathBuf::from(data),
        None => Path::new(profile.filter(|profile| !profile.is_empty())?).join("AppData\\Local"),
    };
    Some(root.join(program).join("logs"))
}

pub(super) fn os_log(tag: &str, level: Level, message: &str) {
    let line: Vec<u16> = format!("{tag} {}: {message}\n", level.name())
        .replace('\0', " ")
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: the buffer is NUL-terminated UTF-16 that lives through the call.
    unsafe { OutputDebugStringW(line.as_ptr()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_directory_sits_under_local_app_data() {
        let data = OsStr::new(r"C:\Users\u\AppData\Local");
        assert_eq!(
            logs_dir(Some(data), None, "tool"),
            Some(PathBuf::from(r"C:\Users\u\AppData\Local\tool\logs"))
        );
        assert_eq!(
            logs_dir(None, Some(OsStr::new(r"C:\Users\u")), "tool"),
            Some(PathBuf::from(r"C:\Users\u\AppData\Local\tool\logs"))
        );
        assert_eq!(logs_dir(Some(OsStr::new("")), None, "tool"), None);
    }
}
