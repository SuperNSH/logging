use std::fmt;
#[cfg(any(test, not(target_arch = "wasm32")))]
use std::io;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorKind {
    NotAvailable,
    InvalidArgument,
    Cancelled,
    Timeout,
    DiskFull,
    PermissionDenied,
    NotFound,
    Backend,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{}", .kind.code())]
pub struct LoggingError {
    kind: ErrorKind,
    status: Option<i64>,
}

impl LoggingError {
    pub fn new(kind: ErrorKind) -> Self {
        Self { kind, status: None }
    }

    #[must_use]
    pub fn with_status(mut self, status: i64) -> Self {
        self.status = Some(status);
        self
    }

    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    pub fn status(&self) -> Option<i64> {
        self.status
    }

    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    #[cfg(any(test, not(target_arch = "wasm32")))]
    pub(crate) fn from_io(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::NotFound => Self::new(ErrorKind::NotFound),
            io::ErrorKind::PermissionDenied => Self::new(ErrorKind::PermissionDenied),
            io::ErrorKind::StorageFull => Self::new(ErrorKind::DiskFull),
            _ if disk_full(&error) => Self::new(ErrorKind::DiskFull),
            _ => match error.raw_os_error() {
                Some(code) => Self::new(ErrorKind::Backend).with_status(i64::from(code)),
                None => Self::new(ErrorKind::Backend),
            },
        }
    }
}

impl ErrorKind {
    pub fn code(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "ERR_LOGGING_NOT_AVAILABLE",
            ErrorKind::InvalidArgument => "ERR_LOGGING_INVALID_ARGUMENT",
            ErrorKind::Cancelled => "ERR_LOGGING_CANCELLED",
            ErrorKind::Timeout => "ERR_LOGGING_TIMEOUT",
            ErrorKind::DiskFull => "ERR_LOGGING_DISK_FULL",
            ErrorKind::PermissionDenied => "ERR_LOGGING_PERMISSION_DENIED",
            ErrorKind::NotFound => "ERR_LOGGING_NOT_FOUND",
            ErrorKind::Backend => "ERR_LOGGING_BACKEND",
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            ErrorKind::NotAvailable => "File logs are not available on this target.",
            ErrorKind::InvalidArgument => {
                "An option is empty or out of range, such as a zero timeout or an empty directory."
            }
            ErrorKind::Cancelled => "The write was cancelled before it reached the disk.",
            ErrorKind::Timeout => "The write timed out, so the line may not be on disk.",
            ErrorKind::DiskFull => "The disk is full. Free space or lower `max_total_size_bytes`.",
            ErrorKind::PermissionDenied => "The log directory is not writable by this app.",
            ErrorKind::NotFound => "The log file is gone: it was rotated away or cleared.",
            ErrorKind::Backend => "The platform's file service failed.",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[cfg(any(test, not(target_arch = "wasm32")))]
fn disk_full(error: &io::Error) -> bool {
    match error.raw_os_error() {
        #[cfg(unix)]
        Some(28) => true,
        #[cfg(windows)]
        Some(112) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_map_to_their_kinds() {
        assert_eq!(
            LoggingError::from_io(io::Error::from(io::ErrorKind::NotFound)).kind(),
            ErrorKind::NotFound
        );
        assert_eq!(
            LoggingError::from_io(io::Error::from(io::ErrorKind::PermissionDenied)).kind(),
            ErrorKind::PermissionDenied
        );
        #[cfg(unix)]
        assert_eq!(
            LoggingError::from_io(io::Error::from_raw_os_error(28)).kind(),
            ErrorKind::DiskFull
        );
        #[cfg(windows)]
        assert_eq!(
            LoggingError::from_io(io::Error::from_raw_os_error(112)).kind(),
            ErrorKind::DiskFull
        );
        let unclassified = LoggingError::from_io(io::Error::other("unwritable"));
        assert_eq!(unclassified.kind(), ErrorKind::Backend);
        assert_eq!(unclassified.status(), None);
    }
}
