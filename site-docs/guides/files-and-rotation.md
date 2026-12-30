---
title: Files, Rotation & Redaction
summary: Choose where logs go, how they roll, how much disk they use and what gets masked.
---

## Options

Set the options when you build the logger. In TSX they go to `new Logging(...)`. In Rust, `LoggingOptions` is `#[non_exhaustive]`, so start from the default and assign fields.

```tsx
import { Logging } from "nsh-logging";

export const logger = new Logging({
  level: "info",
  fileBaseName: "app",
  rotation: "hourly",
  maxFileSizeBytes: 1_000_000,
  maxTotalSizeBytes: 10_000_000,
  maxAgeMs: 7 * 24 * 60 * 60 * 1000,
  writeTimeoutMs: 5_000,
});
```

```rust
use std::time::Duration;

use nsh_logging::{Level, Logging, LoggingError, LoggingOptions, Rotation};

pub async fn open_logger() -> Result<Logging, LoggingError> {
    let mut options = LoggingOptions::default();
    options.level = Level::Info;
    options.file_base_name = "app".to_owned();
    options.rotation = Rotation::Hourly;
    options.max_file_size_bytes = Some(1_000_000);
    options.max_total_size_bytes = Some(10_000_000);
    options.max_age = Some(Duration::from_secs(7 * 24 * 60 * 60));
    options.write_timeout = Some(Duration::from_secs(5));
    Logging::new(&options).await
}
```

If you pass your own `backend` in TSX, give the file options to the backend as well: `new Logging({ backend: rustBackend({ rotation: "hourly" }) })`. A `rustBackend()` with no argument uses the defaults for directory, file name, rotation and caps.

## Levels

The levels are `debug`, `info`, `warning` and `error`, and the default is `debug`. A write below the logger's level succeeds and is dropped.

## Directory

Without `directory`, the location depends on the platform. See the [overview](/logging/latest/docs/overview/). On macOS, iOS and Android a relative path is placed under the same app data folder. On Linux and Windows it is relative to the working directory.

On the web, `directory` is a slash-separated path under the origin's OPFS root and the default is `nsh-logging`, reported as `opfs:/nsh-logging`. `legacyDirectory()` is `null` in TSX and `legacy_directory()` is `None` in Rust.

## Rotation and caps

`rotation` is `never`, `minutely`, `hourly` or `daily` (the default). Time rotation names files `prefix.YYYY-MM-DD-HH-mm` and its shorter forms.

- `maxFileSizeBytes` rolls to a new file in the middle of an interval, before a write that would pass the cap. The first line in an empty file is always written even if it is longer than the cap. Rolled files are numbered `prefix.1`, `prefix.2`, and so on (`prefix.<date>.1` when rotating). All platforms use this rule.
- `maxTotalSizeBytes` and `maxAgeMs` delete the oldest files first. They run when the logger opens and after each write.
- The total cap can delete the file being written. Keep it well above the size of one file.

## Flush

A successful write means the line reached the backend; call `flush` before you rely on it being on disk. On native targets `flush` syncs file data to the disk. On the web each write closes its writable file before resolving, but `flush` only returns an error recorded by an earlier write and does not fsync.

## Web storage

The web backend uses the browser's Origin Private File System through `navigator.storage.getDirectory()` and `FileSystemFileHandle.createWritable()`. OPFS and Web Locks need a secure context; they need no permission prompt or user gesture.

- Logs are stored per origin, not as visible OS files. They persist across reloads but are best-effort: the browser can evict them under storage pressure, clearing site data deletes them, and private-browsing sessions usually drop them on exit. The library does not call `navigator.storage.persist()`; call it from your app if the log needs persistent-storage status.
- Each append opens the current file with `keepExistingData: true`, seeks to the end, writes the line and closes it. Every append copies the current file, so keep web logs small or capped.
- Cross-tab writes take a Web Lock around append and removal when `navigator.locks` exists. Reads and listings do not take the lock.
- Writable OPFS files need Chrome/Edge 86+ (Chrome Android 109+), Firefox 111+ and Safari/iOS 26+. Safari 15.2 to 18.x opens the logger but the first append fails with `ERR_LOGGING_NOT_AVAILABLE`; browsers without `navigator.storage.getDirectory()` fail at open with the same code.
- `writeTimeoutMs` (`write_timeout`) bounds each write as configured. Other calls, such as `flush`, `files` and `read`, wait at least 30 seconds.

## Redaction

Messages are masked with `[REDACTED]` before they reach the backend or the history.

- A value that follows one of the field names and a `:` or `=`. The default names are `token`, `password`, `secret`, `authorization`, `email` and `phone`.
- Words that look like an email address.
- Words of 20 characters or more that mix letters and digits.

Only the first word after the separator is masked. In `Authorization: Bearer abc123`, that word is `Bearer`, and a short token after it stays. Treat redaction as a safety net, not a guarantee.

Set `redact` to replace the list of field names. The two shape rules still apply.

## Errors

| Code | Meaning |
| --- | --- |
| `ERR_LOGGING_NOT_AVAILABLE` | No file sink on this target, or the browser lacks OPFS writable files |
| `ERR_LOGGING_INVALID_ARGUMENT` | A zero size cap or timeout, an empty name or directory, or an unknown level |
| `ERR_LOGGING_TIMEOUT` | A write or flush did not finish in time, so the line may not be on disk |
| `ERR_LOGGING_DISK_FULL` | The disk or browser storage quota is full |
| `ERR_LOGGING_PERMISSION_DENIED` | The directory is not writable |
| `ERR_LOGGING_NOT_FOUND` | A file or directory is gone |
| `ERR_LOGGING_BACKEND` | Any other failure of the file service |

`ERR_LOGGING_CANCELLED` is declared, but no code in the library currently returns it.

Rust: [options](https://github.com/SuperNSH/logging/blob/master/src/options.rs), [redaction](https://github.com/SuperNSH/logging/blob/master/src/redact.rs).
