use std::{path::PathBuf, sync::PoisonError, time::Duration};

use super::{files, files::FileStore, system, worker::Worker};
use crate::{
    backend::{Backend, BackendFuture, FileStat},
    error::{ErrorKind, LoggingError},
    logging::{LogEntry, format_line},
    options::LoggingOptions,
};

const IO_TIMEOUT: Duration = Duration::from_secs(30);

pub(crate) struct NativeBackend {
    worker: Worker<FileStore>,
    os_log: Option<String>,
}

impl NativeBackend {
    pub(crate) async fn open(options: &LoggingOptions) -> Result<Self, LoggingError> {
        let limit = options.write_timeout.unwrap_or_default().max(IO_TIMEOUT);
        let worker = Worker::start(limit)?;
        let options = options.clone();
        let os_log = options.os_log.then(|| options.file_base_name.clone());
        worker
            .run(move |state| {
                let directory = system::resolve(&options.directory)?;
                let store = FileStore::open(directory, &options)?;
                if options.uses_default_directory()
                    && system::LEGACY_IS_PRIVATE
                    && let Ok(Some(old)) = system::legacy_directory()
                {
                    files::adopt(&old, store.directory(), &options.file_base_name);
                }
                *state = Some(store);
                Ok(())
            })
            .await?;
        Ok(Self { worker, os_log })
    }

    fn with_store<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut FileStore) -> Result<T, LoggingError> + Send + 'static,
    ) -> BackendFuture<'static, Result<T, LoggingError>> {
        self.worker.run(move |state| match state {
            Some(store) => job(store),
            None => Err(LoggingError::new(ErrorKind::Cancelled)),
        })
    }
}

impl Backend for NativeBackend {
    fn append(&self, entry: &LogEntry) -> BackendFuture<'_, Result<(), LoggingError>> {
        let tag = self.os_log.clone();
        let entry = entry.clone();
        self.with_store(move |store| {
            if let Some(tag) = tag {
                system::os_log(&tag, entry.level, &entry.message);
            }
            let mut line = format_line(&entry);
            line.push('\n');
            store.append(line.as_bytes())
        })
    }

    fn flush(&self) -> BackendFuture<'_, Result<(), LoggingError>> {
        let unreported = self.worker.unreported();
        self.with_store(move |store| {
            let lost = unreported
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take();
            store.sync()?;
            lost.map_or(Ok(()), Err)
        })
    }

    fn remove_all(&self, names: &[String]) -> BackendFuture<'_, Result<(), LoggingError>> {
        let names = names.to_vec();
        self.with_store(move |store| store.remove(&names))
    }

    fn files(&self) -> BackendFuture<'_, Result<Vec<FileStat>, LoggingError>> {
        self.with_store(|store| store.files())
    }

    fn directory(&self) -> BackendFuture<'_, Result<String, LoggingError>> {
        self.with_store(|store| Ok(text(store.directory().to_path_buf())))
    }

    fn read(&self, name: &str) -> BackendFuture<'_, Result<String, LoggingError>> {
        let name = name.to_owned();
        self.with_store(move |store| store.read(&name))
    }

    fn legacy_directory(&self) -> BackendFuture<'_, Result<Option<String>, LoggingError>> {
        self.with_store(|store| {
            Ok(system::legacy_directory()?
                .filter(|old| old.is_dir() && old != store.directory())
                .map(text))
        })
    }
}

fn text(path: PathBuf) -> String {
    path.to_string_lossy().into_owned()
}
