---
title: Testing
summary: Test logging code without a filesystem, including failures.
---

## Swap the backend

`memoryBackend` in TSX and `FakeBackend` in Rust keep lines in memory. You can read them back and script the next failure.

```tsx
import { Logging, LoggingError } from "nsh-logging";
import { memoryBackend } from "nsh-logging/memory";

export async function fullDisk(): Promise<string> {
  const backend = memoryBackend();
  const logger = new Logging({ backend });
  await logger.info("saved");
  backend.failNextAppend("ERR_LOGGING_DISK_FULL");
  try {
    await logger.info("lost");
  } catch (error) {
    if (error instanceof LoggingError) return `${error.code} after ${backend.appends()} line`;
  }
  return "no error";
}
```

```rust
use nsh_logging::{ErrorKind, FakeBackend, Logging, LoggingError, LoggingOptions};

pub async fn full_disk() -> Result<(), LoggingError> {
    let backend = FakeBackend::new();
    let logger = Logging::with_backend(backend.clone(), &LoggingOptions::default()).await?;
    logger.info("saved").await?;
    backend.fail_next_append(LoggingError::new(ErrorKind::DiskFull));
    let failed = logger.info("lost").await.map_err(|error| error.code());
    assert_eq!(failed, Err("ERR_LOGGING_DISK_FULL"));
    assert_eq!(backend.lines().len(), 1);
    Ok(())
}
```

A line stored by either backend reads `level time message`, with the time in milliseconds.

Both can also fail a flush, a removal or a file listing, and can be given a file list to test the caps. See the [API reference](/logging/latest/docs/api/rust-and-tsx/).

The library's own tests are in [tests](https://github.com/SuperNSH/logging/blob/master/tests/writer.rs) and the [TSX example](https://github.com/SuperNSH/logging/blob/master/examples/tsx-app/App.tsx).
