use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read as _, Write as _},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use crate::{
    backend::FileStat,
    error::{ErrorKind, LoggingError},
    naming,
    options::{LoggingOptions, Rotation},
};

const ROLL_LIMIT: u32 = 100_000;

pub(crate) type Clock = Box<dyn FnMut() -> SystemTime + Send>;

pub(crate) struct FileStore {
    directory: PathBuf,
    prefix: String,
    rotation: Rotation,
    max_file_size: Option<u64>,
    live: Option<(Option<String>, u32)>,
    unsynced: BTreeSet<String>,
    known: BTreeSet<String>,
    clock: Clock,
}

enum Slot {
    Open(File, u64),
    Taken,
}

impl FileStore {
    pub(crate) fn open(directory: PathBuf, options: &LoggingOptions) -> Result<Self, LoggingError> {
        create_private_directory(&directory)?;
        Ok(Self {
            directory,
            prefix: options.file_base_name.clone(),
            rotation: options.rotation,
            max_file_size: options.max_file_size_bytes,
            live: None,
            unsynced: BTreeSet::new(),
            known: BTreeSet::new(),
            clock: Box::new(SystemTime::now),
        })
    }

    pub(crate) fn directory(&self) -> &Path {
        &self.directory
    }

    pub(crate) fn append(&mut self, line: &[u8]) -> Result<(), LoggingError> {
        let stamp = naming::stamp(self.rotation, naming::unix_seconds((self.clock)()));
        let mut roll = match &self.live {
            Some((live, roll)) if *live == stamp => *roll,
            _ => self.highest_roll(stamp.as_deref())?,
        };
        loop {
            let name = naming::file_name(&self.prefix, stamp.as_deref(), roll);
            if let Slot::Open(mut file, size) = self.slot(&name)? {
                let fits = self
                    .max_file_size
                    .is_none_or(|cap| size == 0 || size + line.len() as u64 <= cap);
                if fits {
                    if let Err(error) = file.write_all(line) {
                        // why: Windows cannot truncate through a handle opened for appending.
                        let _ = OpenOptions::new()
                            .write(true)
                            .open(self.directory.join(&name))
                            .and_then(|file| file.set_len(size));
                        return Err(LoggingError::from_io(error));
                    }
                    self.live = Some((stamp, roll));
                    self.unsynced.insert(name);
                    return Ok(());
                }
            }
            if roll >= ROLL_LIMIT {
                return Err(LoggingError::new(ErrorKind::Backend));
            }
            roll += 1;
        }
    }

    pub(crate) fn sync(&mut self) -> Result<(), LoggingError> {
        while let Some(name) = self.unsynced.first().cloned() {
            match OpenOptions::new()
                .write(true)
                .open(self.directory.join(&name))
            {
                Ok(file) => file.sync_data().map_err(LoggingError::from_io)?,
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(LoggingError::from_io(error)),
            }
            self.unsynced.remove(&name);
        }
        Ok(())
    }

    pub(crate) fn files(&mut self) -> Result<Vec<FileStat>, LoggingError> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.directory).map_err(LoggingError::from_io)? {
            let entry = entry.map_err(LoggingError::from_io)?;
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if naming::parse(&self.prefix, name).is_none() {
                continue;
            }
            let metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(LoggingError::from_io(error)),
            };
            if !metadata.is_file() {
                continue;
            }
            if !self.known.contains(name) {
                if !is_ours(&entry.path()) {
                    continue;
                }
                self.known.insert(name.to_owned());
            }
            files.push(FileStat {
                name: name.to_owned(),
                size: metadata.len(),
                modified: metadata.modified().unwrap_or(UNIX_EPOCH),
            });
        }
        files.sort_by(|a, b| {
            a.modified
                .cmp(&b.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(files)
    }

    pub(crate) fn remove(&mut self, names: &[String]) -> Result<(), LoggingError> {
        for name in names {
            self.confine(name)?;
        }
        for name in names {
            let path = self.directory.join(name);
            if !is_ours(&path) {
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(LoggingError::from_io(error)),
            }
            self.unsynced.remove(name);
            self.known.remove(name);
            self.live = None;
        }
        Ok(())
    }

    pub(crate) fn read(&self, name: &str) -> Result<String, LoggingError> {
        self.confine(name)?;
        let path = self.directory.join(name);
        if !is_ours(&path) {
            return Err(LoggingError::new(ErrorKind::NotFound));
        }
        let bytes = fs::read(path).map_err(LoggingError::from_io)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    fn confine(&self, name: &str) -> Result<(), LoggingError> {
        if naming::is_single_name(name) && naming::parse(&self.prefix, name).is_some() {
            Ok(())
        } else {
            Err(LoggingError::new(ErrorKind::InvalidArgument))
        }
    }

    fn highest_roll(&self, stamp: Option<&str>) -> Result<u32, LoggingError> {
        let mut highest = 0;
        for entry in fs::read_dir(&self.directory).map_err(LoggingError::from_io)? {
            let entry = entry.map_err(LoggingError::from_io)?;
            let file_name = entry.file_name();
            if let Some(parsed) = file_name
                .to_str()
                .and_then(|name| naming::parse(&self.prefix, name))
                && parsed.stamp.as_deref() == stamp
            {
                highest = highest.max(parsed.roll.min(ROLL_LIMIT));
            }
        }
        Ok(highest)
    }

    fn slot(&self, name: &str) -> Result<Slot, LoggingError> {
        let path = self.directory.join(name);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if !metadata.is_file() => return Ok(Slot::Taken),
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(LoggingError::from_io(error)),
        }
        let mut options = OpenOptions::new();
        options.read(true).append(true).create(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&path).map_err(LoggingError::from_io)?;
        let size = file.metadata().map_err(LoggingError::from_io)?.len();
        if size > 0 && !naming::written_here(&head(&mut file).map_err(LoggingError::from_io)?) {
            return Ok(Slot::Taken);
        }
        Ok(Slot::Open(file, size))
    }
}

fn head(file: &mut File) -> io::Result<Vec<u8>> {
    let mut head = Vec::with_capacity(naming::HEAD_BYTES);
    file.take(naming::HEAD_BYTES as u64)
        .read_to_end(&mut head)?;
    Ok(head)
}

pub(crate) fn is_ours(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file())
        && File::open(path)
            .and_then(|mut file| head(&mut file))
            .is_ok_and(|head| naming::written_here(&head))
}

pub(crate) fn create_private_directory(directory: &Path) -> Result<(), LoggingError> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(directory).map_err(LoggingError::from_io)
}

pub(crate) fn adopt(from: &Path, to: &Path, prefix: &str) {
    if from == to {
        return;
    }
    let Ok(entries) = fs::read_dir(from) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let ours = file_name
            .to_str()
            .is_some_and(|name| naming::parse(prefix, name).is_some());
        let target = to.join(&file_name);
        if ours && is_ours(&entry.path()) && fs::symlink_metadata(&target).is_err() {
            let _ = fs::rename(entry.path(), target);
        }
    }
    let _ = fs::remove_dir(from);
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicU64, Ordering::SeqCst},
        },
        time::Duration,
    };

    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("nsh-logging-store-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }

        fn store(&self, rotation: Rotation, cap: Option<u64>, now: &Arc<AtomicU64>) -> FileStore {
            let options = LoggingOptions {
                directory: self.0.to_string_lossy().into_owned(),
                rotation,
                max_file_size_bytes: cap,
                ..LoggingOptions::default()
            };
            let mut store = FileStore::open(self.0.clone(), &options).unwrap();
            let now = Arc::clone(now);
            store.clock = Box::new(move || UNIX_EPOCH + Duration::from_secs(now.load(SeqCst)));
            store
        }

        fn names(&self) -> Vec<String> {
            let mut names: Vec<String> = fs::read_dir(&self.0)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        }

        fn text(&self, name: &str) -> String {
            fs::read_to_string(self.0.join(name)).unwrap()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const LINE: &[u8] = b"info 1 0123456789\n";

    #[test]
    fn a_new_day_starts_at_the_first_name_and_leaves_yesterday_alone() {
        let scratch = Scratch::new("new-day");
        let now = Arc::new(AtomicU64::new(86_400 - 1));
        let mut store = scratch.store(Rotation::Daily, Some(40), &now);
        for _ in 0..3 {
            store.append(LINE).unwrap();
        }
        now.store(86_400, SeqCst);
        store.append(LINE).unwrap();
        assert_eq!(
            scratch.names(),
            ["log.1970-01-01", "log.1970-01-01.1", "log.1970-01-02"]
        );
        assert_eq!(scratch.text("log.1970-01-01").len(), LINE.len() * 2);
        assert_eq!(scratch.text("log.1970-01-02").len(), LINE.len());
    }

    #[test]
    fn a_second_session_continues_the_highest_file_and_keeps_the_cap() {
        let scratch = Scratch::new("second-session");
        let now = Arc::new(AtomicU64::new(0));
        let mut first = scratch.store(Rotation::Never, Some(40), &now);
        for _ in 0..3 {
            first.append(LINE).unwrap();
        }
        drop(first);
        let mut second = scratch.store(Rotation::Never, Some(40), &now);
        for _ in 0..2 {
            second.append(LINE).unwrap();
        }
        assert_eq!(scratch.names(), ["log", "log.1", "log.2"]);
        assert_eq!(scratch.text("log.1").len(), LINE.len() * 2);
        assert_eq!(scratch.text("log.2").len(), LINE.len());
    }

    #[test]
    fn a_line_after_another_logger_removed_the_live_file_reaches_a_new_one() {
        let scratch = Scratch::new("removed-by-another");
        let now = Arc::new(AtomicU64::new(0));
        let mut writer = scratch.store(Rotation::Never, None, &now);
        let mut other = scratch.store(Rotation::Never, None, &now);
        writer.append(LINE).unwrap();
        other.remove(&["log".to_owned()]).unwrap();
        writer.append(LINE).unwrap();
        writer.sync().unwrap();
        assert_eq!(scratch.text("log").len(), LINE.len());
    }

    #[test]
    fn foreign_files_are_neither_written_listed_read_nor_removed() {
        let scratch = Scratch::new("foreign");
        let now = Arc::new(AtomicU64::new(0));
        let mut store = scratch.store(Rotation::Never, None, &now);
        fs::write(scratch.0.join("log"), "an app's own file").unwrap();
        fs::create_dir(scratch.0.join("log.1")).unwrap();
        store.append(LINE).unwrap();
        let listed: Vec<String> = store.files().unwrap().into_iter().map(|f| f.name).collect();
        assert_eq!(listed, ["log.2"]);
        assert_eq!(
            store.read("log").unwrap_err().code(),
            "ERR_LOGGING_NOT_FOUND"
        );
        store
            .remove(&["log".to_owned(), "log.2".to_owned()])
            .unwrap();
        assert_eq!(scratch.text("log"), "an app's own file");
        assert_eq!(scratch.names(), ["log", "log.1"]);
    }

    #[cfg(unix)]
    #[test]
    fn a_link_with_a_log_name_is_not_followed() {
        let scratch = Scratch::new("link");
        let now = Arc::new(AtomicU64::new(0));
        let mut store = scratch.store(Rotation::Never, None, &now);
        fs::write(scratch.0.join("target"), "info 1 elsewhere\n").unwrap();
        std::os::unix::fs::symlink(scratch.0.join("target"), scratch.0.join("log")).unwrap();
        store.append(LINE).unwrap();
        store.remove(&["log".to_owned()]).unwrap();
        assert_eq!(scratch.text("target"), "info 1 elsewhere\n");
        assert_eq!(scratch.names(), ["log", "log.1", "target"]);
    }

    #[test]
    fn names_that_are_not_this_loggers_are_refused() {
        let scratch = Scratch::new("refused");
        let now = Arc::new(AtomicU64::new(0));
        let mut store = scratch.store(Rotation::Never, None, &now);
        store.append(LINE).unwrap();
        for name in ["..", ".", "", "sub/log", "sub\\log", "../log", "keep.txt"] {
            let refused = store
                .remove(&["log".to_owned(), name.to_owned()])
                .unwrap_err();
            assert_eq!(refused.code(), "ERR_LOGGING_INVALID_ARGUMENT", "{name}");
            assert_eq!(
                store.read(name).unwrap_err().code(),
                "ERR_LOGGING_INVALID_ARGUMENT"
            );
        }
        assert_eq!(store.read("log").unwrap().len(), LINE.len());
    }

    #[test]
    fn old_files_move_into_the_new_directory_and_others_stay() {
        let old = Scratch::new("adopt-old");
        let new = Scratch::new("adopt-new");
        fs::create_dir_all(&old.0).unwrap();
        fs::create_dir_all(&new.0).unwrap();
        fs::write(old.0.join("log.2026-01-01"), "info 1 old\n").unwrap();
        fs::write(old.0.join("keep.txt"), "info 1 kept\n").unwrap();
        adopt(&old.0, &new.0, "log");
        assert_eq!(new.names(), ["log.2026-01-01"]);
        assert_eq!(old.names(), ["keep.txt"]);
    }
}
