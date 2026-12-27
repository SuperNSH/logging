use std::{fs, path::PathBuf};

use nsh_logging::{FakeBackend, Logging, LoggingOptions, Rotation};

struct Directory(PathBuf);

impl Directory {
    fn new(test: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("nsh-logging-api-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    fn options(&self) -> LoggingOptions {
        let mut options = LoggingOptions::default();
        options.directory = self.0.to_string_lossy().into_owned();
        options.rotation = Rotation::Never;
        options
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn files_are_listed_and_read_back() {
    let directory = Directory::new("read");
    let mut options = directory.options();
    options.max_file_size_bytes = Some(40);
    let logger = Logging::new(&options).await.unwrap();
    logger.info("the first line").await.unwrap();
    logger.info("the second line").await.unwrap();

    let files = logger.files().await.unwrap();
    let names: Vec<&str> = files.iter().map(|file| file.name.as_str()).collect();
    assert_eq!(names, ["log", "log.1"]);
    assert!(
        logger
            .read("log")
            .await
            .unwrap()
            .ends_with("the first line\n")
    );
    assert!(
        logger
            .read("log.1")
            .await
            .unwrap()
            .ends_with("the second line\n")
    );
    assert_eq!(logger.directory().await.unwrap(), options.directory);
}

#[tokio::test]
async fn read_refuses_what_this_logger_did_not_write() {
    let directory = Directory::new("refused");
    let logger = Logging::new(&directory.options()).await.unwrap();
    fs::write(directory.0.join("log.1"), "someone else's file").unwrap();

    for name in ["../log", "a/b", "a\\b", "", "..", "notes.txt"] {
        let error = logger.read(name).await.unwrap_err();
        assert_eq!(error.code(), "ERR_LOGGING_INVALID_ARGUMENT", "{name:?}");
    }
    for name in ["log", "log.1"] {
        let error = logger.read(name).await.unwrap_err();
        assert_eq!(error.code(), "ERR_LOGGING_NOT_FOUND", "{name:?}");
    }
}

#[tokio::test]
async fn the_os_log_is_off_unless_asked_for() {
    assert!(!LoggingOptions::default().os_log);
}

#[tokio::test]
async fn an_injected_backend_answers_the_new_calls() {
    let backend = FakeBackend::new();
    backend.set_content("log", "info 1 kept\n");
    let logger = Logging::with_backend(backend, &LoggingOptions::default())
        .await
        .unwrap();
    assert_eq!(logger.directory().await.unwrap(), "memory");
    assert_eq!(logger.read("log").await.unwrap(), "info 1 kept\n");
    assert_eq!(
        logger.read("log.9").await.unwrap_err().code(),
        "ERR_LOGGING_NOT_FOUND"
    );
    assert_eq!(logger.legacy_directory().await.unwrap(), None);
}

#[tokio::test]
#[cfg(any(target_os = "linux", target_os = "windows"))]
async fn the_old_directory_is_named_while_it_exists() {
    let old = std::env::temp_dir().join("nsh-logging");
    fs::create_dir_all(&old).unwrap();
    let directory = Directory::new("legacy");
    let logger = Logging::new(&directory.options()).await.unwrap();
    assert_eq!(
        logger.legacy_directory().await.unwrap(),
        Some(old.to_string_lossy().into_owned())
    );
}
