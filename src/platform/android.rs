use std::{
    ffi::{c_char, c_int},
    panic::catch_unwind,
    path::{Path, PathBuf},
};

use jni::{
    JavaVM, jni_sig, jni_str,
    objects::{JObject, JString},
};

use super::{c_text, chunks};
use crate::{
    error::{ErrorKind, LoggingError},
    options::Level,
};

const DIRECTORY_NAME: &str = "nsh-logging";
const OS_LOG_BYTES: usize = 3000;

pub(super) const LEGACY_IS_PRIVATE: bool = true;

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

impl From<jni::errors::Error> for LoggingError {
    fn from(_: jni::errors::Error) -> Self {
        LoggingError::new(ErrorKind::Backend)
    }
}

pub(super) fn resolve(directory: &str) -> Result<PathBuf, LoggingError> {
    let chosen = Path::new(directory);
    Ok(if chosen.is_absolute() {
        chosen.to_path_buf()
    } else {
        files_dir()?.join(chosen)
    })
}

pub(super) fn fallback_directory(_program: &str) -> Option<PathBuf> {
    Some(PathBuf::from("logs"))
}

pub(super) fn legacy_directory() -> Result<Option<PathBuf>, LoggingError> {
    Ok(Some(files_dir()?.join(DIRECTORY_NAME)))
}

fn files_dir() -> Result<PathBuf, LoggingError> {
    let context = catch_unwind(ndk_context::android_context)
        .map_err(|_| LoggingError::new(ErrorKind::NotAvailable))?;
    if context.vm().is_null() || context.context().is_null() {
        return Err(LoggingError::new(ErrorKind::NotAvailable));
    }
    // SAFETY: `from_raw` wants a live, non-null VM, which the check above and the
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) };
    vm.attach_current_thread(|env| {
        // SAFETY: the context is the process's own global reference, which lives as long
        let application = unsafe { JObject::from_raw(env, context.context().cast()) };
        let files = env
            .call_method(
                &application,
                jni_str!("getFilesDir"),
                jni_sig!("()Ljava/io/File;"),
                &[],
            )?
            .l()?;
        if files.is_null() {
            return Err(LoggingError::new(ErrorKind::NotAvailable));
        }
        let absolute = env
            .call_method(
                &files,
                jni_str!("getAbsolutePath"),
                jni_sig!("()Ljava/lang/String;"),
                &[],
            )?
            .l()?;
        let path = env.as_cast::<JString>(&absolute)?.try_to_string(env)?;
        Ok::<_, LoggingError>(PathBuf::from(path))
    })
}

pub(super) fn os_log(tag: &str, level: Level, message: &str) {
    let priority = match level {
        Level::Debug => 3,
        Level::Info => 4,
        Level::Warning => 5,
        Level::Error => 6,
    };
    let tag = c_text(tag);
    for part in chunks(message, OS_LOG_BYTES) {
        let part = c_text(part);
        // SAFETY: both pointers are NUL-terminated strings that live through the call.
        unsafe { __android_log_write(priority, tag.as_ptr(), part.as_ptr()) };
    }
}
