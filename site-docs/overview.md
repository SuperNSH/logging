---
title: Overview & Installation
summary: Local log files with rotation, disk caps and redaction for Native Shell Rust and TSX apps.
---

## Why nsh-logging

`nsh-logging` writes your app's log lines to files on the device. It rotates them by time, caps how much disk they use, and masks secrets before anything is written.

- **Rust crate (`nsh-logging`)**: `Logging`, `LoggingOptions` and a `FakeBackend` for tests.
- **TSX package (`nsh-logging`)**: the same calls in camelCase, running on the Rust crate, plus `memoryBackend` for tests.

## Installation

```bash
nsh add nsh-logging
```

For Rust only:

```bash
cargo add nsh-logging
```

The NSH version it needs is set in [nsh.json](https://github.com/SuperNSH/logging/blob/master/nsh.json).

## Quick start

Each call resolves once, with success or a `LoggingError` that carries a stable code.

```tsx
import { Logging, LoggingError } from "nsh-logging";

const logger = new Logging({
  fileBaseName: "app",
  maxFileSizeBytes: 1_000_000,
  maxTotalSizeBytes: 10_000_000,
});

export async function recordCheckout(orderId: string): Promise<void> {
  try {
    await logger.info(`checkout started order=${orderId}`);
    await logger.flush();
  } catch (error) {
    if (error instanceof LoggingError) console.log(error.code);
  }
}
```

```rust
use nsh_logging::{Logging, LoggingError, LoggingOptions};

pub async fn record_checkout(order_id: &str) -> Result<(), LoggingError> {
    let mut options = LoggingOptions::default();
    options.file_base_name = "app".to_owned();
    options.max_file_size_bytes = Some(1_000_000);
    options.max_total_size_bytes = Some(10_000_000);

    let logger = Logging::new(&options).await?;
    logger.info(&format!("checkout started order={order_id}")).await?;
    logger.flush().await
}
```

## Platform support

| Platform | Log files | Where they go when `directory` is not set |
| --- | --- | --- |
| macOS, iOS | Yes | `logs` under the app's data directory; `~/Library/Logs/<program>` without one |
| Android | Yes | `logs` under the app's data directory |
| Linux | Yes | `logs` under the app's data directory; `~/.local/state/<program>/logs` without one |
| Windows | Yes | `logs` under the app's data directory; `%LOCALAPPDATA%\<program>\logs` without one |
| Web | Yes, in the browser's origin-private file system (OPFS) | `opfs:/nsh-logging` |

CI runs the Rust file tests and the TSX round trip on the three desktop runners, on Android API 30 and 34 emulators, and the round trip in a headless browser for the web. Its iOS simulator step has not finished in any run, so iOS is unverified at runtime. It has no physical devices. See [what CI does](https://github.com/SuperNSH/logging/blob/master/README.md).

## Limits

- **Use a directory that only the logger writes to.** `clean` and the size and age caps touch only files whose names match `fileBaseName` and whose contents start with a log line; other files are left alone.
- The default depends on the app data directory. A Rust program outside an NSH app falls back to the platform log directory listed above; set `directory` if you need a fixed place.
- `logs()` returns what this logger instance wrote, up to 1000 entries. It does not read the files.
- There is no console transport and no custom line format. `osLog` (`os_log` in Rust) also mirrors each redacted line to the platform log or browser console.
- On the web, logs live in the origin's OPFS: they are not visible in the OS file manager, can be evicted under storage pressure, and are deleted when site data is cleared. `flush()` does not fsync there. Writable OPFS files need Chrome/Edge 86+ (Chrome Android 109+), Firefox 111+ or Safari/iOS 26+; older Safari opens the logger but writes fail with `ERR_LOGGING_NOT_AVAILABLE`.
- Options are fixed when the logger is built.

## Next

- [Files, rotation and redaction](/logging/latest/docs/guides/files-and-rotation/)
- [Testing](/logging/latest/docs/guides/testing/)
- [API reference](/logging/latest/docs/api/rust-and-tsx/)
