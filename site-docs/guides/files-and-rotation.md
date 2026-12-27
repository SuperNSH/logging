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

## Rotation and caps

`rotation` is `never`, `minutely`, `hourly` or `daily` (the default).

- `maxFileSizeBytes` rolls to a new file in the middle of an interval. macOS, iOS and Android roll before a write that would pass the cap. Linux and Windows rename a file once it has reached the cap, so it can end slightly larger.
- `maxTotalSizeBytes` and `maxAgeMs` delete the oldest files first. They run when the logger opens and after each write.
- The total cap can delete the file being written. Keep it well above the size of one file.

## Flush

A successful write means the line was handed to the background writer. Call `flush` before you rely on it being on disk.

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
| `ERR_LOGGING_NOT_AVAILABLE` | No file sink on this platform |
| `ERR_LOGGING_INVALID_ARGUMENT` | A zero size cap or timeout, an empty name or directory, or an unknown level |
| `ERR_LOGGING_TIMEOUT` | A write or flush did not finish in time, so the line may not be on disk |
| `ERR_LOGGING_DISK_FULL` | The disk is full |
| `ERR_LOGGING_PERMISSION_DENIED` | The directory is not writable |
| `ERR_LOGGING_NOT_FOUND` | A file or directory is gone |
| `ERR_LOGGING_BACKEND` | Any other failure of the file service |

`ERR_LOGGING_CANCELLED` is declared, but no code in the library currently returns it.

Rust: [options](https://github.com/SuperNSH/logging/blob/master/src/options.rs), [redaction](https://github.com/SuperNSH/logging/blob/master/src/redact.rs).
