use std::{
    env,
    error::Error as _,
    ffi::OsStr,
    fs,
    future::ready,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

use tracing_appender::{
    non_blocking::{NonBlocking, NonBlockingBuilder, WorkerGuard},
    rolling::{InitError, RollingFileAppender, Rotation as FileRotation},
};

use crate::{
    backend::{Backend, BackendFuture, FileStat},
    error::{ErrorKind, LoggingError},
    logging::{LogEntry, format_line},
    options::{LoggingOptions, Rotation},
};

const SECS_PER_MINUTE: i64 = 60;
const SECS_PER_HOUR: i64 = 60 * SECS_PER_MINUTE;
const SECS_PER_DAY: i64 = 24 * SECS_PER_HOUR;

struct WriterPair {
    writer: NonBlocking,
    _guard: WorkerGuard,
}

struct WriterState {
    pair: Option<WriterPair>,
    written: u64,
    handed: u64,
    file_name: String,
}

pub(crate) struct NativeBackend {
    directory: PathBuf,
    prefix: String,
    rotation: Rotation,
    max_file_size: Option<u64>,
    state: Mutex<WriterState>,
}

impl NativeBackend {
    pub(crate) fn new(options: &LoggingOptions) -> Result<Self, LoggingError> {
        let directory = resolve_directory(options)?;
        fs::create_dir_all(&directory).map_err(LoggingError::from_io)?;
        let backend = Self {
            directory,
            prefix: options.file_base_name.clone(),
            rotation: options.rotation,
            max_file_size: options.max_file_size_bytes,
            state: Mutex::new(WriterState {
                pair: None,
                written: 0,
                handed: 0,
                file_name: String::new(),
            }),
        };
        let mut state = backend.lock();
        backend.start_writer(&mut state)?;
        state.handed = backend.bytes_on_disk()?;
        drop(state);
        Ok(backend)
    }

    fn lock(&self) -> MutexGuard<'_, WriterState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn start_writer(&self, state: &mut WriterState) -> Result<(), LoggingError> {
        let file_name = interval_file_name(self.rotation, &self.prefix);
        let written = match fs::metadata(self.directory.join(&file_name)) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(LoggingError::from_io(error)),
        };
        let appender = RollingFileAppender::builder()
            .rotation(file_rotation(self.rotation))
            .filename_prefix(&self.prefix)
            .build(&self.directory)
            .map_err(init_error)?;
        let (writer, guard) = NonBlockingBuilder::default()
            .lossy(true)
            .thread_name("nsh-logging")
            .finish(appender);
        state.pair = Some(WriterPair {
            writer,
            _guard: guard,
        });
        state.written = written;
        state.file_name = file_name;
        Ok(())
    }

    fn roll_on_size(&self, state: &mut WriterState) -> Result<(), LoggingError> {
        state.pair = None;
        let from = self.directory.join(&state.file_name);
        match from.try_exists() {
            Ok(true) => {
                let aside = first_free_name(&self.directory, &state.file_name)?;
                fs::rename(&from, self.directory.join(aside)).map_err(LoggingError::from_io)?;
            }
            Ok(false) => {}
            Err(error) => return Err(LoggingError::from_io(error)),
        }
        self.start_writer(state)
    }

    fn append_line(&self, entry: &LogEntry) -> Result<(), LoggingError> {
        let mut state = self.lock();
        if state.pair.is_none() {
            self.start_writer(&mut state)?;
        }
        if self.max_file_size.is_some_and(|cap| state.written >= cap) {
            self.roll_on_size(&mut state)?;
        }
        let line = format!("{}\n", format_line(entry));
        let Some(pair) = state.pair.as_mut() else {
            return Err(LoggingError::new(ErrorKind::Backend));
        };
        let dropped = pair.writer.error_counter().dropped_lines();
        pair.writer
            .write_all(line.as_bytes())
            .map_err(LoggingError::from_io)?;
        if pair.writer.error_counter().dropped_lines() > dropped {
            return Err(LoggingError::new(ErrorKind::Backend));
        }
        state.written = state.written.saturating_add(line.len() as u64);
        state.handed = state.handed.saturating_add(line.len() as u64);
        Ok(())
    }

    fn drain(&self) -> Result<(), LoggingError> {
        let mut state = self.lock();
        state.pair = None;
        if self.bytes_on_disk()? >= state.handed {
            Ok(())
        } else {
            Err(LoggingError::new(ErrorKind::Timeout))
        }
    }

    fn bytes_on_disk(&self) -> Result<u64, LoggingError> {
        Ok(self.list_files()?.iter().map(|file| file.size).sum())
    }

    fn list_files(&self) -> Result<Vec<FileStat>, LoggingError> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.directory).map_err(LoggingError::from_io)? {
            let entry = entry.map_err(LoggingError::from_io)?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            let metadata = entry.metadata().map_err(LoggingError::from_io)?;
            if !metadata.is_file() {
                continue;
            }
            files.push(FileStat {
                name: name.to_owned(),
                size: metadata.len(),
                modified: metadata.modified().map_err(LoggingError::from_io)?,
            });
        }
        Ok(files)
    }

    fn remove_files(&self, names: &[String]) -> Result<(), LoggingError> {
        let mut state = self.lock();
        if state.handed > self.bytes_on_disk()? {
            state.pair = None;
        }
        for name in names {
            self.remove_one(&mut state, name)?;
        }
        Ok(())
    }

    fn remove_one(&self, state: &mut WriterState, name: &str) -> Result<(), LoggingError> {
        confined_name(name)?;
        let path = self.directory.join(name);
        let size = match fs::metadata(&path) {
            Ok(metadata) => metadata.len(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => 0,
            Err(error) => return Err(LoggingError::from_io(error)),
        };
        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(LoggingError::from_io(error)),
        }?;
        state.handed = state.handed.saturating_sub(size);
        Ok(())
    }
}

impl Backend for NativeBackend {
    fn append(&self, entry: &LogEntry) -> BackendFuture<'_, Result<(), LoggingError>> {
        Box::pin(ready(self.append_line(entry)))
    }

    fn flush(&self) -> BackendFuture<'_, Result<(), LoggingError>> {
        Box::pin(ready(self.drain()))
    }

    fn remove_all(&self, names: &[String]) -> BackendFuture<'_, Result<(), LoggingError>> {
        Box::pin(ready(self.remove_files(names)))
    }

    fn files(&self) -> BackendFuture<'_, Result<Vec<FileStat>, LoggingError>> {
        Box::pin(ready(self.list_files()))
    }
}

fn resolve_directory(options: &LoggingOptions) -> Result<PathBuf, LoggingError> {
    if !options.directory.trim().is_empty() {
        return Ok(PathBuf::from(&options.directory));
    }
    logs_dir(
        env::var_os("XDG_DATA_HOME").as_deref(),
        env::var_os("HOME").as_deref(),
    )
}

fn logs_dir(xdg_data_home: Option<&OsStr>, home: Option<&OsStr>) -> Result<PathBuf, LoggingError> {
    let data_home = match xdg_data_home
        .filter(|xdg| !xdg.is_empty())
        .map(Path::new)
        .filter(|xdg| xdg.is_absolute())
    {
        Some(xdg) => xdg.to_path_buf(),
        None => {
            let home = home
                .filter(|home| !home.is_empty())
                .map(Path::new)
                .ok_or_else(|| LoggingError::new(ErrorKind::InvalidArgument))?;
            home.join(".local/share")
        }
    };
    Ok(data_home.join("nsh-logging").join("logs"))
}

fn init_error(error: InitError) -> LoggingError {
    match error
        .source()
        .and_then(|source| source.downcast_ref::<io::Error>())
    {
        Some(error) => LoggingError::from_io(match error.raw_os_error() {
            Some(code) => io::Error::from_raw_os_error(code),
            None => io::Error::from(error.kind()),
        }),
        None => LoggingError::new(ErrorKind::Backend),
    }
}

fn file_rotation(rotation: Rotation) -> FileRotation {
    match rotation {
        Rotation::Never => FileRotation::NEVER,
        Rotation::Minutely => FileRotation::MINUTELY,
        Rotation::Hourly => FileRotation::HOURLY,
        Rotation::Daily => FileRotation::DAILY,
    }
}

fn interval_file_name(rotation: Rotation, prefix: &str) -> String {
    file_name_at(rotation, prefix, unix_seconds())
}

fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |passed| passed.as_secs() as i64)
}

fn file_name_at(rotation: Rotation, prefix: &str, secs: i64) -> String {
    let (year, month, day) = civil_from_days(secs.div_euclid(SECS_PER_DAY));
    match rotation {
        Rotation::Never => prefix.to_owned(),
        Rotation::Daily => format!("{prefix}.{year:04}-{month:02}-{day:02}"),
        Rotation::Hourly | Rotation::Minutely => {
            let time_of_day = secs.rem_euclid(SECS_PER_DAY);
            let name = format!(
                "{prefix}.{year:04}-{month:02}-{day:02}-{:02}",
                time_of_day / SECS_PER_HOUR
            );
            if rotation == Rotation::Minutely {
                format!(
                    "{name}-{:02}",
                    time_of_day / SECS_PER_MINUTE % SECS_PER_MINUTE
                )
            } else {
                name
            }
        }
    }
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_pattern = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_pattern + 2) / 5 + 1;
    let month = if month_pattern < 10 {
        month_pattern + 3
    } else {
        month_pattern - 9
    };
    (
        if month <= 2 { year + 1 } else { year },
        month as u32,
        day as u32,
    )
}

fn first_free_name(directory: &Path, name: &str) -> Result<String, LoggingError> {
    for index in 1..=u64::MAX {
        let candidate = format!("{name}.{index}");
        match directory.join(&candidate).try_exists() {
            Ok(false) => return Ok(candidate),
            Ok(true) => {}
            Err(error) => return Err(LoggingError::from_io(error)),
        }
    }
    Err(LoggingError::new(ErrorKind::Backend))
}

fn confined_name(name: &str) -> Result<(), LoggingError> {
    if name.is_empty() || name == "." || name == ".." || name.contains(['/', '\\']) {
        return Err(LoggingError::new(ErrorKind::InvalidArgument));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_names_spell_dates_as_tracing_appender_does() {
        assert_eq!(file_name_at(Rotation::Never, "log", 0), "log");
        assert_eq!(file_name_at(Rotation::Daily, "log", 0), "log.1970-01-01");
        assert_eq!(
            file_name_at(Rotation::Hourly, "log", 0),
            "log.1970-01-01-00"
        );
        assert_eq!(
            file_name_at(Rotation::Minutely, "log", 0),
            "log.1970-01-01-00-00"
        );
        assert_eq!(
            file_name_at(Rotation::Minutely, "log", 1_582_981_500),
            "log.2020-02-29-13-05"
        );
        assert_eq!(
            file_name_at(Rotation::Hourly, "log", 1_582_981_500),
            "log.2020-02-29-13"
        );
    }

    #[test]
    fn february_twenty_ninth_exists_only_in_leap_years() {
        assert_eq!(
            file_name_at(Rotation::Daily, "log", 951_782_400),
            "log.2000-02-29"
        );
        assert_eq!(
            file_name_at(Rotation::Daily, "log", 4_107_456_000),
            "log.2100-02-28"
        );
        assert_eq!(
            file_name_at(Rotation::Daily, "log", 4_107_542_400),
            "log.2100-03-01"
        );
    }

    #[test]
    fn an_absolute_xdg_data_home_wins() {
        let directory = logs_dir(Some(OsStr::new("/data")), Some(OsStr::new("/home/u"))).unwrap();
        assert_eq!(directory, PathBuf::from("/data/nsh-logging/logs"));
    }

    #[test]
    fn an_unset_or_relative_xdg_data_home_falls_back_to_home() {
        for xdg in [
            None,
            Some(OsStr::new("")),
            Some(OsStr::new("relative/data")),
        ] {
            let directory = logs_dir(xdg, Some(OsStr::new("/home/u"))).unwrap();
            assert_eq!(
                directory,
                PathBuf::from("/home/u/.local/share/nsh-logging/logs")
            );
        }
    }

    #[test]
    fn without_a_home_the_default_directory_is_refused() {
        let refused = logs_dir(None, None).unwrap_err();
        assert_eq!(refused.code(), "ERR_LOGGING_INVALID_ARGUMENT");
        let directory = logs_dir(Some(OsStr::new("/data")), None).unwrap();
        assert_eq!(directory, PathBuf::from("/data/nsh-logging/logs"));
    }

    #[test]
    fn a_name_that_could_leave_the_directory_is_refused() {
        assert_eq!(confined_name("log.2026-11-09"), Ok(()));
        for escaping in ["..", ".", "", "sub/log", "sub\\log", "../log"] {
            let refused = confined_name(escaping).unwrap_err();
            assert_eq!(refused.code(), "ERR_LOGGING_INVALID_ARGUMENT");
        }
    }

    #[test]
    fn appended_lines_drain_to_the_directory_and_survive_deletion() {
        use crate::options::Level;

        let directory = env::temp_dir().join(format!("nsh-logging-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        let options = LoggingOptions {
            directory: directory.to_string_lossy().into_owned(),
            ..LoggingOptions::default()
        };
        let backend = NativeBackend::new(&options).unwrap();
        let entry = LogEntry {
            time_ms: 0,
            level: Level::Debug,
            message: "drained".to_owned(),
        };
        backend.append_line(&entry).unwrap();
        backend.drain().unwrap();
        let files = backend.list_files().unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, interval_file_name(Rotation::Daily, "log"));
        let written = fs::read_to_string(directory.join(&files[0].name)).unwrap();
        assert_eq!(written, "debug 0 drained\n");
        backend.remove_files(&[files[0].name.clone()]).unwrap();
        assert!(backend.list_files().unwrap().is_empty());
        backend.drain().unwrap();
        let _ = fs::remove_dir_all(&directory);
    }
}
