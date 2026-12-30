use std::future::ready;

use nsh_logging::{
    Backend, BackendFuture, ErrorKind, FileStat, LogEntry, Logging, LoggingError, LoggingOptions,
};

fn options() -> LoggingOptions {
    LoggingOptions::default()
}

#[derive(Clone, Copy, Default)]
struct NoFileSink;

impl Backend for NoFileSink {
    fn append(&self, _entry: &LogEntry) -> BackendFuture<'_, Result<(), LoggingError>> {
        unavailable()
    }

    fn flush(&self) -> BackendFuture<'_, Result<(), LoggingError>> {
        unavailable()
    }

    fn remove_all(&self, _names: &[String]) -> BackendFuture<'_, Result<(), LoggingError>> {
        unavailable()
    }

    fn files(&self) -> BackendFuture<'_, Result<Vec<FileStat>, LoggingError>> {
        unavailable()
    }
}

fn unavailable<T: Send + 'static>() -> BackendFuture<'static, Result<T, LoggingError>> {
    Box::pin(ready(Err(LoggingError::new(ErrorKind::NotAvailable))))
}

#[tokio::test]
async fn a_backend_that_answers_not_available_surfaces_its_code() {
    let logger = Logging::with_backend(NoFileSink, &options()).await.unwrap();

    let error = logger.info("nowhere to write").await.unwrap_err();
    assert_eq!(error.code(), "ERR_LOGGING_NOT_AVAILABLE");
    assert_eq!(
        logger.clean().await.unwrap_err().code(),
        "ERR_LOGGING_NOT_AVAILABLE"
    );
    assert_eq!(
        logger.flush().await.unwrap_err().code(),
        "ERR_LOGGING_NOT_AVAILABLE"
    );

    assert!(logger.logs().await.unwrap().is_empty());
}
