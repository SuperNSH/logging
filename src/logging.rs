use std::{
    collections::VecDeque,
    fmt,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Waker},
    time::{Duration, UNIX_EPOCH},
};

use tokio::sync::Mutex as WriteGate;

use crate::{
    backend::{Backend, FileStat},
    deadline,
    error::{ErrorKind, LoggingError},
    naming,
    options::{Level, LoggingOptions},
    redact,
};

const HISTORY_LIMIT: usize = 1000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEntry {
    pub time_ms: u64,
    pub level: Level,
    pub message: String,
}

pub(crate) fn format_line(entry: &LogEntry) -> String {
    format!("{} {} {}", entry.level.name(), entry.time_ms, entry.message)
}

struct Shared {
    options: LoggingOptions,
    gate: WriteGate<()>,
    history: Mutex<VecDeque<LogEntry>>,
    backend: Arc<dyn Backend>,
}

impl Shared {
    fn history(&self) -> MutexGuard<'_, VecDeque<LogEntry>> {
        self.history.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn enforce_caps(&self) -> Result<(), LoggingError> {
        let (max_total, max_age) = (self.options.max_total_size_bytes, self.options.max_age);
        if max_total.is_none() && max_age.is_none() {
            return Ok(());
        }
        let mut files = self.backend.files().await?;
        files.sort_by(|a, b| {
            a.modified
                .cmp(&b.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
        let mut total: u64 = files.iter().map(|file| file.size).sum();
        let mut doomed = Vec::new();
        for file in &files {
            let over = max_total.is_some_and(|cap| total > cap);
            let expired = max_age.is_some_and(|limit| age_of(file) > limit);
            if !over && !expired {
                break;
            }
            total = total.saturating_sub(file.size);
            doomed.push(file.name.clone());
        }
        if doomed.is_empty() {
            Ok(())
        } else {
            self.backend.remove_all(&doomed).await
        }
    }
}

#[derive(Clone)]
pub struct Logging {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Logging {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Logging")
            .field("options", &self.shared.options)
            .finish_non_exhaustive()
    }
}

impl Logging {
    pub async fn new(options: &LoggingOptions) -> Result<Self, LoggingError> {
        options.validate()?;
        let backend = crate::platform::default_backend(options).await?;
        Self::start(backend, options.clone()).await
    }

    pub async fn with_backend(
        backend: impl Backend + 'static,
        options: &LoggingOptions,
    ) -> Result<Self, LoggingError> {
        options.validate()?;
        Self::start(Arc::new(backend), options.clone()).await
    }

    async fn start(
        backend: Arc<dyn Backend>,
        options: LoggingOptions,
    ) -> Result<Self, LoggingError> {
        let shared = Arc::new(Shared {
            options,
            gate: WriteGate::new(()),
            history: Mutex::new(VecDeque::new()),
            backend,
        });
        let _ = shared.enforce_caps().await;
        Ok(Self { shared })
    }

    pub async fn log(&self, message: &str, level: Level) -> Result<(), LoggingError> {
        self.log_at(now_ms(), message, level).await
    }

    pub(crate) async fn log_at(
        &self,
        time_ms: u64,
        message: &str,
        level: Level,
    ) -> Result<(), LoggingError> {
        if level < self.shared.options.level {
            return Ok(());
        }
        let entry = LogEntry {
            time_ms,
            level,
            message: redact::redact(message, &self.shared.options.redact),
        };
        self.write(entry).await
    }

    pub async fn debug(&self, message: &str) -> Result<(), LoggingError> {
        self.log(message, Level::Debug).await
    }

    pub async fn info(&self, message: &str) -> Result<(), LoggingError> {
        self.log(message, Level::Info).await
    }

    pub async fn warning(&self, message: &str) -> Result<(), LoggingError> {
        self.log(message, Level::Warning).await
    }

    pub async fn error(&self, message: &str) -> Result<(), LoggingError> {
        self.log(message, Level::Error).await
    }

    pub async fn log_exception(
        &self,
        error: &(impl fmt::Display + ?Sized),
        stack: Option<&str>,
    ) -> Result<(), LoggingError> {
        let message = match stack {
            Some(stack) => format!("{error}\n{stack}"),
            None => format!("{error}"),
        };
        self.log(&message, Level::Error).await
    }

    pub async fn logs(&self) -> Result<Vec<LogEntry>, LoggingError> {
        Ok(self.shared.history().iter().cloned().collect())
    }

    pub async fn files(&self) -> Result<Vec<FileStat>, LoggingError> {
        let _gate = self.shared.gate.lock().await;
        self.shared.backend.files().await
    }

    pub async fn directory(&self) -> Result<String, LoggingError> {
        self.shared.backend.directory().await
    }

    pub async fn legacy_directory(&self) -> Result<Option<String>, LoggingError> {
        self.shared.backend.legacy_directory().await
    }

    pub async fn read(&self, name: &str) -> Result<String, LoggingError> {
        if !naming::is_single_name(name) {
            return Err(LoggingError::new(ErrorKind::InvalidArgument));
        }
        let _gate = self.shared.gate.lock().await;
        self.shared.backend.read(name).await
    }

    pub(crate) async fn remove_all(&self, names: &[String]) -> Result<(), LoggingError> {
        let _gate = self.shared.gate.lock().await;
        self.shared.backend.remove_all(names).await
    }

    pub async fn clean(&self) -> Result<(), LoggingError> {
        let _gate = self.shared.gate.lock().await;
        let names: Vec<String> = self
            .shared
            .backend
            .files()
            .await?
            .into_iter()
            .map(|file| file.name)
            .collect();
        self.shared.backend.remove_all(&names).await?;
        self.shared.history().clear();
        Ok(())
    }

    pub async fn flush(&self) -> Result<(), LoggingError> {
        let _gate = self.shared.gate.lock().await;
        self.shared.backend.flush().await
    }

    async fn write(&self, entry: LogEntry) -> Result<(), LoggingError> {
        let Some(limit) = self.shared.options.write_timeout else {
            return self.write_serialized(entry).await;
        };
        deadline::within(limit, self.write_serialized(entry))
            .await
            .unwrap_or_else(|| Err(LoggingError::new(ErrorKind::Timeout)))
    }

    async fn write_serialized(&self, entry: LogEntry) -> Result<(), LoggingError> {
        let _gate = self.shared.gate.lock().await;
        self.shared.backend.append(&entry).await?;
        self.record(entry);
        let _ = self.shared.enforce_caps().await;
        Ok(())
    }

    fn record(&self, entry: LogEntry) {
        let mut history = self.shared.history();
        history.push_back(entry);
        while history.len() > HISTORY_LIMIT {
            history.pop_front();
        }
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        let mut flush = self.backend.flush();
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        let _ = flush.as_mut().poll(&mut context);
    }
}

fn age_of(file: &FileStat) -> Duration {
    Duration::from_millis(now_ms())
        .saturating_sub(file.modified.duration_since(UNIX_EPOCH).unwrap_or_default())
}

#[cfg(target_arch = "wasm32")]
fn now_ms() -> u64 {
    js_sys::Date::now() as u64
}

#[cfg(not(target_arch = "wasm32"))]
fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|passed| passed.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FakeBackend;

    fn options() -> LoggingOptions {
        LoggingOptions {
            directory: "/tmp/nsh-logging-tests".to_owned(),
            ..LoggingOptions::default()
        }
    }

    #[tokio::test]
    async fn a_write_below_the_level_is_dropped_without_reaching_the_backend() {
        let backend = FakeBackend::new();
        let strict = LoggingOptions {
            level: Level::Error,
            ..options()
        };
        let logger = Logging::with_backend(backend.clone(), &strict)
            .await
            .unwrap();
        logger.debug("quiet").await.unwrap();
        logger.error("loud").await.unwrap();
        assert_eq!(backend.appends(), 1);
        assert_eq!(backend.lines().len(), 1);
        let logs = logger.logs().await.unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].message, "loud");
        assert_eq!(logs[0].level, Level::Error);
    }

    #[tokio::test]
    async fn a_failure_is_recorded_with_its_stack_and_clean_empties_the_logs() {
        let backend = FakeBackend::new();
        let logger = Logging::with_backend(backend.clone(), &options())
            .await
            .unwrap();
        logger
            .log_exception(&LoggingError::new(ErrorKind::NotFound), Some("at payment"))
            .await
            .unwrap();
        let logs = logger.logs().await.unwrap();
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].level, Level::Error);
        assert!(logs[0].message.contains("ERR_LOGGING_NOT_FOUND"));
        assert!(logs[0].message.contains("at payment"));

        logger.clean().await.unwrap();
        assert!(logger.logs().await.unwrap().is_empty());
        logger.flush().await.unwrap();
        assert_eq!(backend.flushes(), 1);
    }
}
