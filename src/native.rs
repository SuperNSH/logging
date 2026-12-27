use std::{
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use nsh_core::prelude::*;

use crate::{
    Logging, LoggingError,
    backend::FileStat,
    error::ErrorKind,
    logging::LogEntry,
    options::{Level, LoggingOptions, Rotation},
};

#[derive(JsObject, Clone, Debug, Default)]
pub struct NativeLoggingOptions {
    pub level: Option<String>,
    pub directory: Option<String>,
    pub file_base_name: Option<String>,
    pub rotation: Option<String>,
    pub max_file_size_bytes: Option<u64>,
    pub max_total_size_bytes: Option<u64>,
    pub max_age_ms: Option<u64>,
    pub redact: Option<Vec<String>>,
    pub write_timeout_ms: Option<u64>,
    pub os_log: Option<bool>,
}

#[derive(JsObject, Clone, Debug)]
pub struct NativeFileStat {
    pub name: String,
    pub size: u64,
    pub modified_ms: u64,
}

#[derive(JsObject, Clone, Debug)]
pub struct NativeLogEntry {
    pub time_ms: u64,
    pub level: String,
    pub message: String,
}

struct InitState {
    options: NativeLoggingOptions,
    defaults: LoggingOptions,
    logging: tokio::sync::Mutex<Option<Logging>>,
}

#[class]
pub struct NativeLogging {
    state: Arc<InitState>,
}

#[class]
impl NativeLogging {
    pub fn new(options: Option<NativeLoggingOptions>) -> NativeLogging {
        NativeLogging {
            state: Arc::new(InitState {
                options: options.unwrap_or_default(),
                defaults: LoggingOptions::default(),
                logging: tokio::sync::Mutex::new(None),
            }),
        }
    }

    pub async fn log(this: Instance<Self>, message: String, level: String) -> Result<(), JsError> {
        let level = parse_level(&level).ok_or_else(|| {
            invalid("level must be \"debug\", \"info\", \"warning\" or \"error\"")
        })?;
        let logging = ensure(&this).await?;
        logging.log(&message, level).await.map_err(into_js)
    }

    pub async fn debug(this: Instance<Self>, message: String) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.debug(&message).await.map_err(into_js)
    }

    pub async fn info(this: Instance<Self>, message: String) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.info(&message).await.map_err(into_js)
    }

    pub async fn warning(this: Instance<Self>, message: String) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.warning(&message).await.map_err(into_js)
    }

    pub async fn error(this: Instance<Self>, message: String) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.error(&message).await.map_err(into_js)
    }

    pub async fn log_exception(
        this: Instance<Self>,
        error: String,
        stack: Option<String>,
    ) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging
            .log_exception(&error, stack.as_deref())
            .await
            .map_err(into_js)
    }

    pub async fn append(
        this: Instance<Self>,
        time_ms: u64,
        level: String,
        message: String,
    ) -> Result<(), JsError> {
        let level = parse_level(&level).ok_or_else(|| {
            invalid("level must be \"debug\", \"info\", \"warning\" or \"error\"")
        })?;
        let logging = ensure(&this).await?;
        logging
            .log_at(time_ms, &message, level)
            .await
            .map_err(into_js)
    }

    pub async fn files(this: Instance<Self>) -> Result<Vec<NativeFileStat>, JsError> {
        let logging = ensure(&this).await?;
        let files = logging.files().await.map_err(into_js)?;
        Ok(files.into_iter().map(native_file).collect())
    }

    pub async fn remove_all(this: Instance<Self>, names: Vec<String>) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.remove_all(&names).await.map_err(into_js)
    }

    pub async fn directory(this: Instance<Self>) -> Result<String, JsError> {
        let logging = ensure(&this).await?;
        logging.directory().await.map_err(into_js)
    }

    pub async fn legacy_directory(this: Instance<Self>) -> Result<Option<String>, JsError> {
        let logging = ensure(&this).await?;
        logging.legacy_directory().await.map_err(into_js)
    }

    pub async fn read(this: Instance<Self>, name: String) -> Result<String, JsError> {
        let logging = ensure(&this).await?;
        logging.read(&name).await.map_err(into_js)
    }

    pub async fn logs(this: Instance<Self>) -> Result<Vec<NativeLogEntry>, JsError> {
        let logging = ensure(&this).await?;
        let entries = logging.logs().await.map_err(into_js)?;
        Ok(entries.into_iter().map(native_entry).collect())
    }

    pub async fn clean(this: Instance<Self>) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.clean().await.map_err(into_js)
    }

    pub async fn flush(this: Instance<Self>) -> Result<(), JsError> {
        let logging = ensure(&this).await?;
        logging.flush().await.map_err(into_js)
    }
}

impl Default for NativeLogging {
    fn default() -> Self {
        Self::new(None)
    }
}

async fn ensure(this: &Instance<NativeLogging>) -> Result<Logging, JsError> {
    let state = this.with(|native| Arc::clone(&native.state));
    let mut started = state.logging.lock().await;
    if let Some(logging) = started.as_ref() {
        return Ok(logging.clone());
    }
    let options = merge(state.options.clone(), state.defaults.clone())?;
    let logging = Logging::new(&options).await.map_err(into_js)?;
    *started = Some(logging.clone());
    Ok(logging)
}

fn into_js(error: LoggingError) -> JsError {
    JsError::Error(error.kind().message().to_owned()).with_code(error.code())
}

fn invalid(message: &str) -> JsError {
    JsError::Error(message.to_owned()).with_code(ErrorKind::InvalidArgument.code())
}

fn parse_level(name: &str) -> Option<Level> {
    match name {
        "debug" => Some(Level::Debug),
        "info" => Some(Level::Info),
        "warning" => Some(Level::Warning),
        "error" => Some(Level::Error),
        _ => None,
    }
}

fn parse_rotation(name: &str) -> Option<Rotation> {
    match name {
        "never" => Some(Rotation::Never),
        "minutely" => Some(Rotation::Minutely),
        "hourly" => Some(Rotation::Hourly),
        "daily" => Some(Rotation::Daily),
        _ => None,
    }
}

fn native_entry(entry: LogEntry) -> NativeLogEntry {
    NativeLogEntry {
        time_ms: entry.time_ms,
        level: entry.level.name().to_owned(),
        message: entry.message,
    }
}

fn native_file(file: FileStat) -> NativeFileStat {
    NativeFileStat {
        name: file.name,
        size: file.size,
        modified_ms: file
            .modified
            .duration_since(UNIX_EPOCH)
            .map(|passed| passed.as_millis() as u64)
            .unwrap_or(0),
    }
}

#[cfg(test)]
fn to_logging_options(options: NativeLoggingOptions) -> Result<LoggingOptions, JsError> {
    merge(options, LoggingOptions::default())
}

fn merge(
    options: NativeLoggingOptions,
    defaults: LoggingOptions,
) -> Result<LoggingOptions, JsError> {
    let level = match options.level.as_deref() {
        None => defaults.level,
        Some(name) => parse_level(name).ok_or_else(|| {
            invalid("level must be \"debug\", \"info\", \"warning\" or \"error\"")
        })?,
    };
    let rotation = match options.rotation.as_deref() {
        None => defaults.rotation,
        Some(name) => parse_rotation(name).ok_or_else(|| {
            invalid("rotation must be \"never\", \"minutely\", \"hourly\" or \"daily\"")
        })?,
    };
    let mut merged = defaults;
    merged.level = level;
    merged.rotation = rotation;
    if let Some(directory) = options.directory {
        merged.directory = directory;
    }
    if let Some(name) = options.file_base_name {
        merged.file_base_name = name;
    }
    if let Some(redact) = options.redact {
        merged.redact = redact;
    }
    merged.max_file_size_bytes = options.max_file_size_bytes;
    merged.max_total_size_bytes = options.max_total_size_bytes;
    merged.max_age = options.max_age_ms.map(Duration::from_millis);
    merged.write_timeout = options.write_timeout_ms.map(Duration::from_millis);
    merged.os_log = options.os_log.unwrap_or(false);
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_level_and_rotation_has_the_name_tsx_uses() {
        assert_eq!(parse_level("debug"), Some(Level::Debug));
        assert_eq!(parse_level("info"), Some(Level::Info));
        assert_eq!(parse_level("warning"), Some(Level::Warning));
        assert_eq!(parse_level("error"), Some(Level::Error));
        assert_eq!(parse_level("critical"), None);
        assert_eq!(parse_level("verbose"), None);
        assert_eq!(parse_rotation("never"), Some(Rotation::Never));
        assert_eq!(parse_rotation("minutely"), Some(Rotation::Minutely));
        assert_eq!(parse_rotation("hourly"), Some(Rotation::Hourly));
        assert_eq!(parse_rotation("daily"), Some(Rotation::Daily));
        assert_eq!(parse_rotation("weekly"), None);
    }

    #[test]
    fn unset_options_keep_the_defaults_and_unknown_ones_are_refused() {
        let options = to_logging_options(NativeLoggingOptions::default()).unwrap();
        assert_eq!(options, LoggingOptions::default());

        let refused = to_logging_options(NativeLoggingOptions {
            level: Some("verbose".to_owned()),
            ..NativeLoggingOptions::default()
        });
        assert!(refused.is_err());

        let refused = to_logging_options(NativeLoggingOptions {
            rotation: Some("weekly".to_owned()),
            ..NativeLoggingOptions::default()
        });
        assert!(refused.is_err());
    }
}
