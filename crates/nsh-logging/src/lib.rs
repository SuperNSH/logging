mod backend;
mod error;
mod fake;
mod logging;
mod native;
mod options;
mod platform;
mod redact;

use nsh_core::prelude::*;

pub use backend::{Backend, BackendFuture, FileStat};
pub use error::{ErrorKind, LoggingError};
pub use fake::FakeBackend;
pub use logging::{LogEntry, Logging};
pub use native::{NativeLogEntry, NativeLogging, NativeLoggingOptions};
pub use options::{Level, LoggingOptions, Rotation};
pub use redact::redact;

#[native_module("nsh-logging/native")]
fn native(registry: &mut Registry) {
    registry.class::<NativeLogging>();
}
