use std::{
    env,
    ffi::c_char,
    path::{Path, PathBuf},
};

use super::{c_text, chunks};
use crate::{error::LoggingError, options::Level};

const DIRECTORY_NAME: &str = "nsh-logging";
const OS_LOG_BYTES: usize = 960;

pub(super) const LEGACY_IS_PRIVATE: bool = cfg!(target_os = "ios");

unsafe extern "C" {
    fn supernsh_logging_os_log(category: *const c_char, kind: u8, message: *const c_char);
}

pub(super) fn resolve(directory: &str) -> Result<PathBuf, LoggingError> {
    let chosen = Path::new(directory);
    Ok(if chosen.is_absolute() {
        chosen.to_path_buf()
    } else {
        support_root().join(chosen)
    })
}

pub(super) fn fallback_directory(program: &str) -> Option<PathBuf> {
    home().map(|home| home.join("Library/Logs").join(program))
}

pub(super) fn legacy_directory() -> Result<Option<PathBuf>, LoggingError> {
    Ok(Some(support_root().join(DIRECTORY_NAME)))
}

fn home() -> Option<PathBuf> {
    env::var_os("HOME")
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

fn support_root() -> PathBuf {
    home().map_or_else(env::temp_dir, |home| {
        home.join("Library/Application Support")
    })
}

pub(super) fn os_log(tag: &str, level: Level, message: &str) {
    let kind = match level {
        Level::Debug => 0x02,
        Level::Info => 0x01,
        Level::Warning => 0x00,
        Level::Error => 0x10,
    };
    let category = c_text(tag);
    for part in chunks(message, OS_LOG_BYTES) {
        let part = c_text(part);
        // SAFETY: both pointers are NUL-terminated strings that live through the call.
        unsafe { supernsh_logging_os_log(category.as_ptr(), kind, part.as_ptr()) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_directory_is_anchored_and_an_absolute_one_stays() {
        let chosen = resolve("/tmp/nsh-logging-apple-tests").unwrap();
        assert_eq!(chosen, PathBuf::from("/tmp/nsh-logging-apple-tests"));

        let anchored = resolve("logs").unwrap();
        assert!(anchored.is_absolute() && anchored.ends_with("logs"));
    }
}
