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
| macOS, iOS | Yes | `Library/Application Support/nsh-logging` under `HOME` |
| Android | Yes, compile-checked only | `nsh-logging` inside the app's files directory |
| Linux | Yes | `nsh-logging` inside the system temp directory |
| Windows | Yes | `nsh-logging` inside the system temp directory |
| Web | No. Storage calls fail with `ERR_LOGGING_NOT_AVAILABLE` | |

CI has no Android or iOS device. See [what CI does](https://github.com/SuperNSH/logging/blob/master/README.md).

## Limits

- **Use a directory that only the logger writes to.** `clean` and the size and age caps delete files in the log directory without checking their names.
- On Linux and Windows the default is in the temp directory, which other apps using this library share and the system may clear. Set `directory`.
- `logs()` returns what this logger instance wrote, up to 1000 entries. It does not read the files.
- There is no console output and no custom line format.
- Options are fixed when the logger is built.

## Next

- [Files, rotation and redaction](/logging/latest/docs/guides/files-and-rotation/)
- [Testing](/logging/latest/docs/guides/testing/)
- [API reference](/logging/latest/docs/api/rust-and-tsx/)
