# nsh-logging

Local log files with rotation, bounded disk use and redaction, for [Native Shell](https://nsh.dev) apps in Rust and in TSX. The API follows the parts of [`talker`](https://pub.dev/packages/talker) and [`react-native-logs`](https://github.com/onubo/react-native-logs) that fit local files: levels, exception logging, history read-back, clearing, and a construction-time severity filter.

What it does:

- Writes log lines to local files through a non-blocking writer, rotated by time (`never`, `minutely`, `hourly`, `daily`).
- Bounds disk use with `max_file_size_bytes`, `max_total_size_bytes` and `max_age`. An oversized file rolls mid-interval and the oldest files are deleted first.
- Redacts tokens and personal fields before anything is written.
- Resolves every call exactly once: success, a coded failure such as `ERR_LOGGING_DISK_FULL`, or a cancel.
- Has the same names in Rust and TypeScript, with the TypeScript spellings in camelCase.

`docs/parity.md` lists every reference API and what it does here. `docs/decisions.md` says why each choice was made.

## Install

In the app's directory:

```sh
nsh add nsh-logging
```

Needs NSH 0.11.0 or later.

The TSX imports are `nsh-logging`, `nsh-logging/rust` and `nsh-logging/memory`.

## Try the demo

The demo in `examples/demo` shows the surface end to end: a memory logger with the four levels, a redaction write, a thrown exception logged with its stack, a newest-first history and `clean`; a logger built at `warning` dropping a debug write; the Rust crate's file logger writing and flushing, with error codes surfaced where no file sink exists; and a logger built with a zero timeout whose every write answers `ERR_LOGGING_INVALID_ARGUMENT`. Open it on the web at https://supernsh.github.io/logging/ (the web has no file sink, so the file section answers `ERR_LOGGING_NOT_AVAILABLE` there), or download a build of the latest `master`:

| Platform | Download |
|---|---|
| macOS (Apple silicon) | [logging-demo-macos-arm64.zip](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-macos-arm64.zip) |
| macOS (Intel) | [logging-demo-macos-x86_64.zip](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-macos-x86_64.zip) |
| Linux x86_64 | [logging-demo-linux-x86_64.tar.gz](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-linux-x86_64.tar.gz) |
| Linux arm64 | [logging-demo-linux-arm64.tar.gz](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-linux-arm64.tar.gz) |
| Windows x86_64 | [logging-demo-windows-x86_64.zip](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-windows-x86_64.zip) |
| Windows arm64 | [logging-demo-windows-arm64.zip](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-windows-arm64.zip) |
| iOS simulator | [logging-demo-ios-simulator.zip](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-ios-simulator.zip) |
| Android (arm64) | [logging-demo-android.apk](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-android.apk) |
| Web (static site) | [logging-demo-web.tar.gz](https://github.com/SuperNSH/logging/releases/latest/download/logging-demo-web.tar.gz) |

- **macOS:** the app is signed ad hoc, not notarized, and needs macOS 14 or later. macOS quarantines what a browser downloads, so clear that before opening it: `xattr -dr com.apple.quarantine <the unzipped .app>`.
- **iOS simulator:** an arm64 simulator build, so it needs Xcode with an iOS simulator runtime on an Apple silicon Mac. Unzip it and install it on a booted simulator with `xcrun simctl install booted <the unzipped .app>`, or drag the `.app` onto the simulator window.

## Install and use it in Rust

Add the crate to `Cargo.toml`:

```toml
[dependencies]
nsh-logging = "0.4"
```

```rust
use nsh_logging::{Level, Logging, LoggingOptions};

async fn write() -> Result<(), nsh_logging::LoggingError> {
    let logger = Logging::new(&LoggingOptions::default()).await?;
    logger.log("ordered", Level::Info).await?;
    logger.warning("the pizza is over").await?;
    logger.logs().await?;
    logger.flush().await?;
    Ok(())
}
```

`LoggingOptions` is `#[non_exhaustive]` with a `Default`: `level`, `directory`, `file_base_name`, `rotation`, the three caps, `redact` and `write_timeout`. Options are fixed at construction.

Tests and other non-file uses pass a backend with `Logging::with_backend`, for example `FakeBackend::new()`.

## Install and use it in TSX

After `nsh add nsh-logging`, import as below. From a local checkout instead, add a path dependency in the app's `nsh.json`:

```json
{
  "name": "My app",
  "id": "com.example.app",
  "version": "0.1.0",
  "build": 1,
  "entry": "App.tsx",
  "dependencies": {
    "nsh-logging": { "path": "path/to/logging" }
  }
}
```

```tsx
import { Logging } from "nsh-logging";
import { rustBackend } from "nsh-logging/rust";

const logger = new Logging({ backend: rustBackend() });
await logger.info("ordered");
await logger.flush();
```

`memoryBackend()` from `nsh-logging/memory` is the backend for tests and demos that need no filesystem:

```tsx
import { Logging } from "nsh-logging";
import { memoryBackend } from "nsh-logging/memory";

const logger = new Logging({ backend: memoryBackend() });
```

`examples/demo` is the app from [Try the demo](#try-the-demo). `examples/tsx-app` holds the TSX example and its `nsh test` suite, and `examples/rust-app` holds the Rust example and its headless test.

## Platforms

| Platform | File sink | Status |
|---|---|---|
| macOS, iOS | `std::fs` through `tracing-appender` | Builds in CI; the real file paths run on the macOS runner |
| Windows | `std::fs`, with its own size roll | Builds and tests in CI |
| Linux | `std::fs`, with its own size roll | Builds and tests in CI |
| Android | `std::fs`, with its own size roll | Compile-checked only; CI has no device |
| Web | none: `ERR_LOGGING_NOT_AVAILABLE` | Compile-checked only; the no-file sink's unit test runs on every desktop runner |

`max_file_size_bytes` rolls differently by family: Apple and Android roll before the write that would outgrow the cap, while Linux and Windows rename the full file aside when a write finds it at the cap. Both rules are tested, and `tests/platform.rs` drives the real writers on each desktop runner.

## Layout

- `src/`: the Rust crate and native module — `logging.rs`, `options.rs`, `error.rs`, `backend.rs`, `fake.rs`, `native.rs`, `redact.rs`, and platform bridges under `src/platform/`.
- `tsx/`: the TypeScript module (`index.ts`, `logging.ts`, `errors.ts`, `options.ts`, `backend.ts`, `redact.ts`, `rust.ts`, `memory.ts`).
- `tests/`: Rust integration tests, including `platform.rs`, which drives the real `Logging::new` on the host runner's own filesystem.
- `examples/demo/`: the NSH demo app packaged for all nine targets.
- `examples/tsx-app/`: the TSX example and `nsh test` suite.
- `examples/rust-app/`: the Rust example and `nsh_testing::Headless` test.
- `docs/`: `brief.md`, `goals.md`, `decisions.md`, `parity.md` and `audit.md`.

## What CI does, and what it does not

CI runs on every push to `master` and on pull requests:

- **Format**: `cargo fmt --all -- --check` for the root crate and `examples/rust-app`.
- **Rust** on Linux, macOS and Windows: Clippy with `-D warnings` over all targets and the test suite for `nsh-logging` and `examples/rust-app`. The tests write real files on each runner's own filesystem through the real `Logging::new`.
- **Package**: `scripts/publish-crates.sh verify` and `scripts/check-nsh-add.sh`, which installs the packaged `.crate` into a fresh TSX app with `nsh add --path` and checks all three exports.
- **Cross-check** for iOS, the iOS simulator, Android and wasm: Clippy for each target. The two iOS targets run in the macOS Rust job.
- **TypeScript**: `nsh check`, `nsh build` with no warnings, and `nsh test` in `examples/tsx-app`, plus `nsh check` in `examples/demo`.
- **Demo**, on `master` only (or manual dispatch with `demo: true`): NSH 0.11.0 is installed with its official installer, `examples/demo` is packaged for macOS, Linux and Windows (x86_64 and arm64), the iOS simulator, Android and web, and the `latest` release is replaced with those nine builds. The six that need no Mac are published first; the Apple ones follow.
- **Pages**, on `master` only: the demo's web build is deployed to GitHub Pages at https://supernsh.github.io/logging/.

CI does **not**:

- run the iOS or Android build on a device or an emulator: both targets are compile-checked, and the desktop runners run the same `std::fs` file code they run;
- fill a runner's disk or refuse a directory's permissions: `ERR_LOGGING_DISK_FULL`, `ERR_LOGGING_PERMISSION_DENIED` and `ERR_LOGGING_NOT_FOUND` are scripted through `FakeBackend` and `memoryBackend`, with the `io::Error`-to-kind mapping proven by a unit test;
- run the wasm binary: the web build is compile-checked, and its no-file answer is unit-tested on the desktop runners and shown in the web demo, but no headless browser drives it.

## Development

Nothing builds on a developer's machine. Compile, test and package in CI, and read the results with `gh run`. `cargo fmt` is the only local command the repo expects.

## License

MIT, as in [LICENSE](LICENSE).
