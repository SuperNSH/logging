# Changelog

## [0.6.1] - 2026-12-30

- Require NSH 0.12.0.

## [0.6.0] - 2026-12-28

### Changed

- Breaking: every app now has its own log directory: the app's data directory plus `logs`. Before, Linux, Windows and some Android apps shared one temporary directory. On iOS and Android old log files move to the new place on first use. On macOS, Linux and Windows they stay where they are, and `legacy_directory()` (`legacyDirectory()` in TSX) names the old place.
- Breaking: `clean()` and the size and age limits only touch files that this logger wrote. Empty files are no longer listed.
- Breaking: file base names with `/`, `\`, `:`, `.` or `..`, and a maximum age of zero, are refused. TSX number options must be whole positive numbers.
- Breaking: a write that fails because the disk is full or access is denied returns `DISK_FULL` or `PERMISSION_DENIED`.
- Linux and Windows roll files like Apple and Android do (`log`, `log.1`, `log.2`). The size limit now holds after a restart and on a new day.
- `flush` syncs to the disk. A cleanup that fails no longer fails the write.
- Redaction hides more: URL parameters and passwords, `access_token` and similar keys, headers, quoted and multi-word values, and email addresses next to punctuation.
- The write timeout works for real files, without a tokio runtime and on the web. File work has its own thread. New files and directories are private to the user on Linux, macOS, iOS and Android.

### Added

- `files`, `directory` and `read(name)` in Rust and TSX.
- A web backend that keeps the log files in the browser's private file system.
- The `os_log` option (`osLog` in TSX), off by default: the redacted line also goes to the system log of the platform, or to the browser console.
- A working `rustBackend` in TSX, with `files`, `removeAll(names)` and the time of each entry.

### Removed

- The `tracing-appender` dependency.

### Web builds

- An app that uses this library on the web now needs the wasm-bindgen command: `cargo install wasm-bindgen-cli --version 0.2.129 --locked`.

The macOS and iOS simulator jobs' commands passed locally on 2026-12-28 while GitHub's macOS runners were busy.

## [0.5.0] - 2026-12-27

- Require NSH 0.11.1.

## [0.4.0] - 2026-12-24

- Require NSH 0.11.0.

## [0.3.0] - 2026-12-19

- Require NSH 0.10.1.

## [0.2.0] - 2026-12-09

- Require NSH 0.9.
- CI run [48341536698](https://github.com/SuperNSH/logging/actions/runs/48341536698) passed every Linux, Windows, Android and web job; with GitHub's macOS runners unavailable, the macOS and iOS jobs' commands passed locally on 2026-12-09.

## [0.1.0] - 2026-11-24

- First release on crates.io.
