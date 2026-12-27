---
title: Rust & TSX API
summary: Public exports of nsh-logging.
---

## TSX

| Import | Exports |
| --- | --- |
| `nsh-logging` | `Logging`, `LoggingError`, `loggingError`, `asLoggingError`, `rustBackend`, `memoryBackend`, `redact`, and the types below |
| `nsh-logging/rust` | `rustBackend` |
| `nsh-logging/memory` | `memoryBackend`, `MemoryLogging`, `MemoryLoggingConfig` |

Types: `LoggingConfig`, `LoggingOptions`, `Level`, `Rotation`, `LogEntry`, `FileStat`, `LoggingBackend`, `LoggingErrorCode`.

```tsx
new Logging(config?: LoggingConfig)

logger.log(message: string, level: Level): Promise<void>
logger.debug(message: string): Promise<void>
logger.info(message: string): Promise<void>
logger.warning(message: string): Promise<void>
logger.error(message: string): Promise<void>
logger.logException(error: string, stack?: string): Promise<void>
logger.logs(): Promise<LogEntry[]>
logger.clean(): Promise<void>
logger.flush(): Promise<void>

rustBackend(options?: LoggingOptions): LoggingBackend
memoryBackend(config?: { files?: FileStat[] }): MemoryLogging
redact(input: string, keys: readonly string[]): string
```

```rust
Logging::new(options: &LoggingOptions).await -> Result<Logging, LoggingError>
Logging::with_backend(backend, options: &LoggingOptions).await -> Result<Logging, LoggingError>

logger.log(message: &str, level: Level)
logger.debug(message: &str)
logger.info(message: &str)
logger.warning(message: &str)
logger.error(message: &str)
logger.log_exception(error: &impl Display, stack: Option<&str>)
logger.logs()
logger.clean()
logger.flush()

redact(input: &str, keys: &[String]) -> String
```

The logger methods are `async` and return `Result<(), LoggingError>`, except `logs()`, which returns `Result<Vec<LogEntry>, LoggingError>`.

## Options

| TSX | Rust | Default |
| --- | --- | --- |
| `level` | `level` | `debug` |
| `directory` | `directory` | Per platform |
| `fileBaseName` | `file_base_name` | `log` |
| `rotation` | `rotation` | `daily` |
| `maxFileSizeBytes` | `max_file_size_bytes` | No cap |
| `maxTotalSizeBytes` | `max_total_size_bytes` | No cap |
| `maxAgeMs` | `max_age` (`Duration`) | No cap |
| `redact` | `redact` | Six field names |
| `writeTimeoutMs` | `write_timeout` (`Duration`) | No limit |

`LoggingConfig` adds `backend`, which defaults to `rustBackend`.

## Rust types

- `Level`: `Debug`, `Info`, `Warning`, `Error`, with `name()`.
- `Rotation`: `Never`, `Minutely`, `Hourly`, `Daily`.
- `LogEntry`: `time_ms`, `level`, `message`.
- `LoggingError`: `new`, `with_status`, `kind()`, `code()`, `status()`.
- `ErrorKind`: `NotAvailable`, `InvalidArgument`, `Cancelled`, `Timeout`, `DiskFull`, `PermissionDenied`, `NotFound`, `Backend`, with `code()` and `message()`.
- `Backend`, `BackendFuture`, `FileStat`: implement `Backend` for your own storage.
- `FakeBackend`: `new`, `fail_next_append`, `fail_next_flush`, `fail_next_remove`, `fail_next_files`, `set_files`, `lines`, `removed`, `appends`, `flushes`, `removes`, `files_reads`.
- `NativeLogging`, `NativeLoggingOptions`, `NativeLogEntry`: the bridge the TSX package calls.

Source: [lib.rs](https://github.com/SuperNSH/logging/blob/master/src/lib.rs), [index.ts](https://github.com/SuperNSH/logging/blob/master/tsx/index.ts).
