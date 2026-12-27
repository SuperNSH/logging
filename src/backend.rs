use std::{
    future::{Future, ready},
    pin::Pin,
    time::SystemTime,
};

use crate::{
    error::{ErrorKind, LoggingError},
    logging::LogEntry,
};

pub type BackendFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStat {
    pub name: String,
    pub size: u64,
    pub modified: SystemTime,
}

pub trait Backend: Send + Sync {
    fn append(&self, entry: &LogEntry) -> BackendFuture<'_, Result<(), LoggingError>>;

    fn flush(&self) -> BackendFuture<'_, Result<(), LoggingError>>;

    fn remove_all(&self, names: &[String]) -> BackendFuture<'_, Result<(), LoggingError>>;

    fn files(&self) -> BackendFuture<'_, Result<Vec<FileStat>, LoggingError>>;

    fn directory(&self) -> BackendFuture<'_, Result<String, LoggingError>> {
        Box::pin(ready(Err(LoggingError::new(ErrorKind::NotAvailable))))
    }

    fn read(&self, _name: &str) -> BackendFuture<'_, Result<String, LoggingError>> {
        Box::pin(ready(Err(LoggingError::new(ErrorKind::NotAvailable))))
    }

    fn legacy_directory(&self) -> BackendFuture<'_, Result<Option<String>, LoggingError>> {
        Box::pin(ready(Ok(None)))
    }
}
