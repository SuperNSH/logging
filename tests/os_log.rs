#![cfg(any(
    target_vendor = "apple",
    target_os = "android",
    target_os = "linux",
    target_os = "windows"
))]

use std::{fs, path::PathBuf};

use nsh_logging::{Logging, LoggingOptions};

// why: CI searches the system's own log for this text after the tests.
const MARKER: &str = "nsh-logging-os-log-marker";

struct Directory(PathBuf);

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

async fn logger(test: &str) -> (Logging, Directory) {
    let directory = Directory(
        std::env::temp_dir().join(format!("nsh-logging-os-{test}-{}", std::process::id())),
    );
    let mut options = LoggingOptions::default();
    options.directory = directory.0.to_string_lossy().into_owned();
    options.os_log = true;
    (Logging::new(&options).await.unwrap(), directory)
}

#[tokio::test]
async fn the_os_log_takes_the_redacted_line_and_the_file_is_still_written() {
    let (logger, _directory) = logger("marker").await;
    logger
        .error(&format!("{MARKER} password=hunter2"))
        .await
        .unwrap();
    logger.flush().await.unwrap();
    let name = logger.files().await.unwrap().remove(0).name;
    let written = logger.read(&name).await.unwrap();
    assert!(written.contains(MARKER));
    assert!(!written.contains("hunter2"));
}

#[cfg(target_os = "windows")]
mod debug_output {
    use std::{ffi::c_void, ptr, slice};

    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
        System::{
            Memory::{
                CreateFileMappingW, FILE_MAP_READ, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
            },
            Threading::{CreateEventW, SetEvent, WaitForSingleObject},
        },
    };

    // why: the size of the buffer OutputDebugString shares with a listener, process id included.
    const BUFFER_BYTES: usize = 4096;

    fn wide(name: &str) -> Vec<u16> {
        name.encode_utf16().chain([0]).collect()
    }

    pub struct Listener {
        ready: HANDLE,
        data: HANDLE,
        mapping: HANDLE,
        view: *const c_void,
    }

    impl Listener {
        pub fn new() -> Self {
            let (ready_name, data_name, buffer_name) = (
                wide("DBWIN_BUFFER_READY"),
                wide("DBWIN_DATA_READY"),
                wide("DBWIN_BUFFER"),
            );
            // SAFETY: the names are NUL-terminated and live through each call.
            unsafe {
                let ready = CreateEventW(ptr::null(), 0, 0, ready_name.as_ptr());
                let data = CreateEventW(ptr::null(), 0, 0, data_name.as_ptr());
                let mapping = CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    ptr::null(),
                    PAGE_READWRITE,
                    0,
                    BUFFER_BYTES as u32,
                    buffer_name.as_ptr(),
                );
                assert!(!ready.is_null() && !data.is_null() && !mapping.is_null());
                let view = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0).Value;
                assert!(!view.is_null());
                Self {
                    ready,
                    data,
                    mapping,
                    view,
                }
            }
        }

        pub fn next(&self) -> Option<String> {
            // SAFETY: the handles are open, and the view is BUFFER_BYTES long while self lives.
            unsafe {
                SetEvent(self.ready);
                if WaitForSingleObject(self.data, 10_000) != WAIT_OBJECT_0 {
                    return None;
                }
                let bytes = slice::from_raw_parts(self.view.cast::<u8>().add(4), BUFFER_BYTES - 4);
                let end = bytes.iter().position(|byte| *byte == 0).unwrap_or(0);
                Some(String::from_utf8_lossy(&bytes[..end]).into_owned())
            }
        }
    }

    impl Drop for Listener {
        fn drop(&mut self) {
            // SAFETY: each was opened by new and is closed once.
            unsafe {
                UnmapViewOfFile(
                    windows_sys::Win32::System::Memory::MEMORY_MAPPED_VIEW_ADDRESS {
                        Value: self.view.cast_mut(),
                    },
                );
                CloseHandle(self.mapping);
                CloseHandle(self.data);
                CloseHandle(self.ready);
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
#[cfg(target_os = "windows")]
async fn a_debugger_sees_the_redacted_line() {
    let (logger, _directory) = logger("debugger").await;
    let (started, listening) = std::sync::mpsc::channel();
    let heard = std::thread::spawn(move || {
        let listener = debug_output::Listener::new();
        started.send(()).unwrap();
        while let Some(line) = listener.next() {
            if line.contains("debugger-only") {
                return Some(line);
            }
        }
        None
    });
    listening.recv().unwrap();
    // why: a writer drops its line when the listener is not yet waiting, so it is sent again.
    for _ in 0..50 {
        logger.warning("debugger-only token=abc123").await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        if heard.is_finished() {
            break;
        }
    }
    let line = heard.join().unwrap().expect("no debug output arrived");
    assert!(
        line.contains("warning: debugger-only token=[REDACTED]"),
        "{line}"
    );
    assert!(!line.contains("abc123"));
}
