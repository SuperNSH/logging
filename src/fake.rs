use std::{
    collections::BTreeMap,
    future::ready,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use crate::{
    backend::{Backend, BackendFuture, FileStat},
    error::{ErrorKind, LoggingError},
    logging::{LogEntry, format_line},
};

#[derive(Clone)]
pub struct FakeBackend {
    state: Arc<Mutex<FakeState>>,
}

#[derive(Default)]
struct FakeState {
    next_append_error: Option<LoggingError>,
    next_flush_error: Option<LoggingError>,
    next_remove_error: Option<LoggingError>,
    next_files_error: Option<LoggingError>,
    files: Vec<FileStat>,
    contents: BTreeMap<String, String>,
    lines: Vec<String>,
    removed: Vec<String>,
    appends: usize,
    flushes: usize,
    removes: usize,
    files_reads: usize,
}

impl Default for FakeBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeBackend {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(FakeState::default())),
        }
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn fail_next_append(&self, error: LoggingError) {
        self.lock().next_append_error = Some(error);
    }

    pub fn fail_next_flush(&self, error: LoggingError) {
        self.lock().next_flush_error = Some(error);
    }

    pub fn fail_next_remove(&self, error: LoggingError) {
        self.lock().next_remove_error = Some(error);
    }

    pub fn fail_next_files(&self, error: LoggingError) {
        self.lock().next_files_error = Some(error);
    }

    pub fn set_files(&self, files: Vec<FileStat>) {
        self.lock().files = files;
    }

    pub fn set_content(&self, name: &str, content: &str) {
        self.lock()
            .contents
            .insert(name.to_owned(), content.to_owned());
    }

    pub fn lines(&self) -> Vec<String> {
        self.lock().lines.clone()
    }

    pub fn removed(&self) -> Vec<String> {
        self.lock().removed.clone()
    }

    pub fn appends(&self) -> usize {
        self.lock().appends
    }

    pub fn flushes(&self) -> usize {
        self.lock().flushes
    }

    pub fn removes(&self) -> usize {
        self.lock().removes
    }

    pub fn files_reads(&self) -> usize {
        self.lock().files_reads
    }
}

impl Backend for FakeBackend {
    fn append(&self, entry: &LogEntry) -> BackendFuture<'_, Result<(), LoggingError>> {
        let mut state = self.lock();
        if let Some(error) = state.next_append_error.take() {
            return Box::pin(ready(Err(error)));
        }
        state.lines.push(format_line(entry));
        state.appends += 1;
        Box::pin(ready(Ok(())))
    }

    fn flush(&self) -> BackendFuture<'_, Result<(), LoggingError>> {
        let mut state = self.lock();
        let answer: Result<(), LoggingError> = state.next_flush_error.take().map_or(Ok(()), Err);
        state.flushes += 1;
        Box::pin(ready(answer))
    }

    fn remove_all(&self, names: &[String]) -> BackendFuture<'_, Result<(), LoggingError>> {
        let mut state = self.lock();
        if let Some(error) = state.next_remove_error.take() {
            return Box::pin(ready(Err(error)));
        }
        state.removed.extend(names.iter().cloned());
        state.removes += 1;
        Box::pin(ready(Ok(())))
    }

    fn files(&self) -> BackendFuture<'_, Result<Vec<FileStat>, LoggingError>> {
        let mut state = self.lock();
        if let Some(error) = state.next_files_error.take() {
            return Box::pin(ready(Err(error)));
        }
        state.files_reads += 1;
        Box::pin(ready(Ok(state.files.clone())))
    }

    fn directory(&self) -> BackendFuture<'_, Result<String, LoggingError>> {
        Box::pin(ready(Ok("memory".to_owned())))
    }

    fn read(&self, name: &str) -> BackendFuture<'_, Result<String, LoggingError>> {
        let answer = self
            .lock()
            .contents
            .get(name)
            .cloned()
            .ok_or_else(|| LoggingError::new(ErrorKind::NotFound));
        Box::pin(ready(answer))
    }
}
