use std::time::Duration;

use crate::{
    error::{ErrorKind, LoggingError},
    naming,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Level {
    #[default]
    Debug,
    Info,
    Warning,
    Error,
}

impl Level {
    pub fn name(self) -> &'static str {
        match self {
            Level::Debug => "debug",
            Level::Info => "info",
            Level::Warning => "warning",
            Level::Error => "error",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Rotation {
    Never,
    Minutely,
    Hourly,
    #[default]
    Daily,
}

const DEFAULT_REDACT: [&str; 6] = [
    "token",
    "password",
    "secret",
    "authorization",
    "email",
    "phone",
];

#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggingOptions {
    pub level: Level,
    pub directory: String,
    pub file_base_name: String,
    pub rotation: Rotation,
    pub max_file_size_bytes: Option<u64>,
    pub max_total_size_bytes: Option<u64>,
    pub max_age: Option<Duration>,
    pub redact: Vec<String>,
    pub write_timeout: Option<Duration>,
    pub os_log: bool,
    pub(crate) default_directory: String,
}

impl Default for LoggingOptions {
    fn default() -> Self {
        let directory = default_directory();
        Self {
            level: Level::Debug,
            default_directory: directory.clone(),
            directory,
            file_base_name: "log".to_owned(),
            rotation: Rotation::Daily,
            max_file_size_bytes: None,
            max_total_size_bytes: None,
            max_age: None,
            redact: DEFAULT_REDACT
                .iter()
                .map(|field| (*field).to_owned())
                .collect(),
            write_timeout: None,
            os_log: false,
        }
    }
}

impl LoggingOptions {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn uses_default_directory(&self) -> bool {
        self.directory == self.default_directory
    }

    pub(crate) fn validate(&self) -> Result<(), LoggingError> {
        if self.max_file_size_bytes == Some(0)
            || self.max_total_size_bytes == Some(0)
            || self.write_timeout == Some(Duration::ZERO)
            || self.max_age == Some(Duration::ZERO)
            || self.file_base_name.trim().is_empty()
            || !naming::is_single_name(&self.file_base_name)
        {
            return Err(LoggingError::new(ErrorKind::InvalidArgument));
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.directory.trim().is_empty() {
            return Err(LoggingError::new(ErrorKind::InvalidArgument));
        }
        Ok(())
    }
}

fn default_directory() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        "nsh-logging".to_owned()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        nsh_core::data_dir()
            .map(|data| data.join("logs"))
            .or_else(crate::platform::fallback_directory)
            .map(|directory| directory.to_string_lossy().into_owned())
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options() -> LoggingOptions {
        LoggingOptions {
            directory: "/tmp/nsh-logging-tests".to_owned(),
            ..LoggingOptions::default()
        }
    }

    #[test]
    fn the_defaults_are_the_documented_ones() {
        let options = LoggingOptions::default();
        assert_eq!(options.level, Level::Debug);
        assert_eq!(options.file_base_name, "log");
        assert_eq!(options.rotation, Rotation::Daily);
        assert_eq!(options.max_file_size_bytes, None);
        assert_eq!(options.max_total_size_bytes, None);
        assert_eq!(options.max_age, None);
        assert_eq!(options.write_timeout, None);
        assert_eq!(
            options.redact,
            DEFAULT_REDACT
                .iter()
                .map(|field| (*field).to_owned())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn zero_caps_and_timeouts_are_refused() {
        let mut options = options();
        options.max_file_size_bytes = Some(0);
        assert_eq!(
            options.validate().unwrap_err().code(),
            "ERR_LOGGING_INVALID_ARGUMENT"
        );
        options.max_file_size_bytes = None;
        options.max_total_size_bytes = Some(0);
        assert!(options.validate().is_err());
        options.max_total_size_bytes = None;
        options.write_timeout = Some(Duration::ZERO);
        assert!(options.validate().is_err());
        options.write_timeout = None;
        options.file_base_name = "  ".to_owned();
        assert!(options.validate().is_err());
        options.file_base_name = "log".to_owned();
        assert!(options.validate().is_ok());
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn an_empty_directory_is_refused_on_native_targets() {
        let options = LoggingOptions {
            directory: String::new(),
            ..options()
        };
        assert!(options.validate().is_err());
    }
}
