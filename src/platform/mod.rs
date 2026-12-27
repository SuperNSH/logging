#[cfg(target_os = "android")]
mod android;
#[cfg(target_vendor = "apple")]
mod apple;
#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]
mod files;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]
mod sink;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_os = "windows")]
mod windows;
#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]
mod worker;

use std::sync::Arc;

use crate::{backend::Backend, error::LoggingError, options::LoggingOptions};

#[cfg(target_os = "android")]
use android as system;
#[cfg(target_vendor = "apple")]
use apple as system;
#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "windows")]
use windows as system;

#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]
use sink::NativeBackend;
#[cfg(target_arch = "wasm32")]
use web::NativeBackend;

#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows",
    target_arch = "wasm32"
))]
pub(crate) async fn default_backend(
    options: &LoggingOptions,
) -> Result<Arc<dyn Backend>, LoggingError> {
    Ok(Arc::new(NativeBackend::open(options).await?))
}

#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows",
    target_arch = "wasm32"
)))]
pub(crate) async fn default_backend(
    _options: &LoggingOptions,
) -> Result<Arc<dyn Backend>, LoggingError> {
    Err(LoggingError::new(crate::error::ErrorKind::NotAvailable))
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]
pub(crate) fn fallback_directory() -> Option<std::path::PathBuf> {
    system::fallback_directory(&program_name())
}

#[cfg(not(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows",
    target_arch = "wasm32"
)))]
pub(crate) fn fallback_directory() -> Option<std::path::PathBuf> {
    None
}

#[cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]
fn program_name() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|path| path.file_stem()?.to_str().map(str::to_owned))
        .filter(|name| crate::naming::is_single_name(name))
        .unwrap_or_else(|| "app".to_owned())
}

#[cfg(any(target_vendor = "apple", target_os = "android"))]
fn chunks(mut text: &str, limit: usize) -> impl Iterator<Item = &str> {
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let end = if text.len() <= limit {
            done = true;
            text.len()
        } else {
            text.floor_char_boundary(limit)
        };
        let (part, rest) = text.split_at(end);
        text = rest;
        Some(part)
    })
}

#[cfg(any(target_vendor = "apple", target_os = "android"))]
fn c_text(text: &str) -> std::ffi::CString {
    std::ffi::CString::new(text.replace('\0', " ")).unwrap_or_default()
}

#[cfg(all(test, any(target_vendor = "apple", target_os = "android")))]
mod tests {
    use super::*;

    #[test]
    fn a_long_message_is_split_between_characters() {
        let text = "é".repeat(10);
        let parts: Vec<&str> = chunks(&text, 5).collect();
        assert_eq!(parts.concat(), text);
        assert!(parts.iter().all(|part| part.len() <= 5));
        assert_eq!(chunks("", 5).collect::<Vec<_>>(), [""]);
    }
}
