#![cfg(not(target_arch = "wasm32"))]

use std::{
    fs,
    future::Future,
    path::{Path, PathBuf},
    pin::pin,
    sync::Arc,
    task::{Context, Poll, Wake, Waker},
    time::{Duration, SystemTime},
};

use nsh_logging::{
    ErrorKind, FakeBackend, FileStat, Logging, LoggingError, LoggingOptions, Rotation, redact,
};

struct Directory(PathBuf);

impl Directory {
    fn new(test: &str) -> Self {
        let path = std::env::temp_dir().join(format!("nsh-logging-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn options(&self) -> LoggingOptions {
        let mut options = LoggingOptions::default();
        options.directory = self.0.to_string_lossy().into_owned();
        options
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(directory: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn text(directory: &Path) -> String {
    names(directory)
        .iter()
        .map(|name| fs::read_to_string(directory.join(name)).unwrap())
        .collect()
}

#[tokio::test]
async fn a_line_written_after_clean_reaches_the_disk() {
    let directory = Directory::new("after-clean");
    let mut options = directory.options();
    options.rotation = Rotation::Never;
    let logger = Logging::new(&options).await.unwrap();
    logger.info("before the clean").await.unwrap();
    logger.flush().await.unwrap();
    logger.clean().await.unwrap();
    logger.info("after the clean").await.unwrap();
    logger.flush().await.unwrap();
    assert!(text(&directory.0).contains("after the clean"));
}

#[tokio::test]
async fn a_line_written_after_the_total_cap_deleted_the_live_file_reaches_the_disk() {
    let directory = Directory::new("after-cap");
    let mut options = directory.options();
    options.rotation = Rotation::Never;
    options.max_total_size_bytes = Some(100);
    let logger = Logging::new(&options).await.unwrap();
    logger.info(&"long ".repeat(30)).await.unwrap();
    logger.flush().await.unwrap();
    logger.info("short").await.unwrap();
    logger.flush().await.unwrap();
    assert!(text(&directory.0).contains("short"));
}

#[tokio::test]
async fn clean_and_the_caps_leave_files_this_library_did_not_write() {
    for (test, rotation) in [
        ("foreign-never", Rotation::Never),
        ("foreign-daily", Rotation::Daily),
    ] {
        let directory = Directory::new(test);
        fs::create_dir_all(&directory.0).unwrap();
        let foreign = [
            ("keep.txt", "an app file"),
            ("log", "not written by this library"),
            ("log.backup", "info 1 looks like a line"),
            ("audit.2026-01-01", "info 1 another logger"),
        ];
        for (name, content) in foreign {
            fs::write(directory.0.join(name), content).unwrap();
        }
        std::thread::sleep(Duration::from_millis(50));
        let mut options = directory.options();
        options.rotation = rotation;
        options.max_age = Some(Duration::from_millis(20));
        let logger = Logging::new(&options).await.unwrap();
        logger.info("mine").await.unwrap();
        logger.flush().await.unwrap();
        logger.clean().await.unwrap();
        for (name, content) in foreign {
            assert_eq!(
                fs::read_to_string(directory.0.join(name)).unwrap_or_default(),
                content,
                "{name} with {rotation:?}"
            );
        }
        assert_eq!(names(&directory.0).len(), foreign.len(), "{rotation:?}");
    }
}

#[tokio::test]
async fn one_loggers_clean_keeps_another_base_names_files() {
    let directory = Directory::new("two-names");
    let first = Logging::new(&directory.options()).await.unwrap();
    let mut options = directory.options();
    options.file_base_name = "audit".to_owned();
    let audit = Logging::new(&options).await.unwrap();
    audit.info("audit trail").await.unwrap();
    audit.flush().await.unwrap();
    first.info("ordinary").await.unwrap();
    first.flush().await.unwrap();
    first.clean().await.unwrap();
    assert!(text(&directory.0).contains("audit trail"));
}

#[test]
fn every_redaction_vector_holds() {
    let source = include_str!("../examples/tsx-app/tests/redaction-vectors.ts");
    let (_, array) = source.split_once("= ").unwrap();
    let vectors: Vec<(String, String)> =
        serde_json::from_str(array.trim_end().trim_end_matches(';')).unwrap();
    let keys = LoggingOptions::default().redact;
    let wrong: Vec<String> = vectors
        .iter()
        .filter(|(input, expected)| redact(input, &keys) != *expected)
        .map(|(input, _)| format!("{input} -> {}", redact(input, &keys)))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[cfg(unix)]
#[tokio::test]
async fn a_write_to_a_read_only_log_file_reports_permission_denied() {
    use std::os::unix::fs::PermissionsExt;

    let directory = Directory::new("read-only");
    let logger = Logging::new(&directory.options()).await.unwrap();
    logger.info("first").await.unwrap();
    logger.flush().await.unwrap();
    for name in names(&directory.0) {
        fs::set_permissions(directory.0.join(name), fs::Permissions::from_mode(0o400)).unwrap();
    }
    let written = logger.info("second").await;
    let flushed = logger.flush().await;
    let error = written.and(flushed).unwrap_err();
    assert_eq!(error.code(), "ERR_LOGGING_PERMISSION_DENIED");
}

#[cfg(target_os = "linux")]
#[tokio::test]
#[ignore = "needs NSH_LOGGING_FULL_DISK, a directory on a tiny file system"]
async fn a_full_disk_reaches_the_caller() {
    let root = std::env::var("NSH_LOGGING_FULL_DISK").unwrap();
    let mut options = LoggingOptions::default();
    options.directory = root.clone();
    let logger = Logging::new(&options).await.unwrap();
    let line = "filler ".repeat(600);
    let mut seen = None;
    for _ in 0..64 {
        if let Err(error) = logger.info(&line).await {
            seen = Some(error.code());
            break;
        }
    }
    let _ = logger.clean().await;
    assert_eq!(seen, Some("ERR_LOGGING_DISK_FULL"));
}

#[tokio::test]
async fn the_size_cap_holds_across_restarts() {
    let directory = Directory::new("restart-cap");
    let mut options = directory.options();
    options.rotation = Rotation::Never;
    options.max_file_size_bytes = Some(100);
    for session in 0..4 {
        let logger = Logging::new(&options).await.unwrap();
        for index in 0..3 {
            logger
                .info(&format!("s-{session} m-{index}"))
                .await
                .unwrap();
        }
        logger.flush().await.unwrap();
    }
    for name in names(&directory.0) {
        let size = fs::metadata(directory.0.join(&name)).unwrap().len();
        assert!(size <= 100, "{name} holds {size} bytes");
    }
}

#[test]
fn the_default_directory_is_not_shared_between_apps() {
    let shared = std::env::temp_dir().join("nsh-logging");
    assert_ne!(PathBuf::from(LoggingOptions::default().directory), shared);
}

#[cfg(unix)]
#[tokio::test]
async fn a_created_log_directory_and_its_files_are_private() {
    use std::os::unix::fs::PermissionsExt;

    let directory = Directory::new("private");
    let logger = Logging::new(&directory.options()).await.unwrap();
    logger.info("mine alone").await.unwrap();
    logger.flush().await.unwrap();
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o077;
    assert_eq!(mode(&directory.0), 0);
    for name in names(&directory.0) {
        assert_eq!(mode(&directory.0.join(&name)), 0, "{name}");
    }
}

#[tokio::test]
async fn a_zero_max_age_is_refused() {
    let mut options = LoggingOptions::default();
    options.max_age = Some(Duration::ZERO);
    let error = Logging::with_backend(FakeBackend::new(), &options)
        .await
        .unwrap_err();
    assert_eq!(error.code(), "ERR_LOGGING_INVALID_ARGUMENT");
}

#[tokio::test]
async fn a_pruning_failure_does_not_fail_the_write() {
    let backend = FakeBackend::new();
    let mut options = LoggingOptions::default();
    options.max_total_size_bytes = Some(10);
    let logger = Logging::with_backend(backend.clone(), &options)
        .await
        .unwrap();
    backend.set_files(vec![FileStat {
        name: "log.2026-01-01".to_owned(),
        size: 100,
        modified: SystemTime::UNIX_EPOCH,
    }]);
    backend.fail_next_remove(LoggingError::new(ErrorKind::PermissionDenied));
    logger.info("on disk already").await.unwrap();
    assert_eq!(logger.logs().await.unwrap().len(), 1);
    backend.fail_next_remove(LoggingError::new(ErrorKind::PermissionDenied));
    Logging::with_backend(backend.clone(), &options)
        .await
        .unwrap();
}

struct Unparker(std::thread::Thread);

impl Wake for Unparker {
    fn wake(self: Arc<Self>) {
        self.0.unpark();
    }
}

fn block_on<F: Future>(future: F) -> F::Output {
    let waker = Waker::from(Arc::new(Unparker(std::thread::current())));
    let mut context = Context::from_waker(&waker);
    let mut future = pin!(future);
    loop {
        if let Poll::Ready(output) = future.as_mut().poll(&mut context) {
            return output;
        }
        std::thread::park_timeout(Duration::from_millis(10));
    }
}

#[test]
fn a_write_timeout_works_outside_a_tokio_runtime() {
    let directory = Directory::new("no-runtime");
    let mut options = directory.options();
    options.write_timeout = Some(Duration::from_secs(5));
    block_on(async {
        let logger = Logging::new(&options).await.unwrap();
        logger.info("no runtime here").await.unwrap();
        logger.flush().await.unwrap();
    });
    assert!(text(&directory.0).contains("no runtime here"));
}
