use std::time::{Duration, UNIX_EPOCH};

use js_sys::{Array, Function, Promise, Reflect};
use tokio::sync::{mpsc, oneshot};
use wasm_bindgen::{
    JsCast, JsValue,
    prelude::{Closure, wasm_bindgen},
};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    DomException, File, FileSystemCreateWritableOptions, FileSystemDirectoryHandle,
    FileSystemFileHandle, FileSystemGetDirectoryOptions, FileSystemGetFileOptions,
    FileSystemWritableFileStream, StorageManager,
};

use crate::{
    backend::{Backend, BackendFuture, FileStat},
    deadline,
    error::{ErrorKind, LoggingError},
    logging::{LogEntry, format_line},
    naming,
    options::{Level, LoggingOptions, Rotation},
};

const ROLL_LIMIT: u32 = 100_000;
const IO_TIMEOUT: Duration = Duration::from_secs(30);

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = debug)]
    fn console_debug(text: &str);
    #[wasm_bindgen(js_namespace = console, js_name = info)]
    fn console_info(text: &str);
    #[wasm_bindgen(js_namespace = console, js_name = warn)]
    fn console_warn(text: &str);
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(text: &str);
}

type Reply<T> = oneshot::Sender<Result<T, LoggingError>>;

enum Request {
    Open(Reply<()>),
    Append(LogEntry, Reply<()>),
    Flush(Reply<()>),
    Remove(Vec<String>, Reply<()>),
    Files(Reply<Vec<FileStat>>),
    Read(String, Reply<String>),
}

pub(super) struct NativeBackend {
    requests: mpsc::UnboundedSender<Request>,
    directory: String,
    limit: Duration,
}

struct Store {
    path: Vec<String>,
    prefix: String,
    rotation: Rotation,
    max_file_size: Option<u64>,
    live: Option<(Option<String>, u32)>,
    os_log: bool,
    lost: Option<LoggingError>,
}

impl NativeBackend {
    pub(super) async fn open(options: &LoggingOptions) -> Result<Self, LoggingError> {
        let path: Vec<String> = options
            .directory
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(str::to_owned)
            .collect();
        if !path.iter().all(|segment| naming::is_single_name(segment)) {
            return Err(LoggingError::new(ErrorKind::InvalidArgument));
        }
        let directory = format!("opfs:/{}", path.join("/"));
        let store = Store {
            path,
            prefix: options.file_base_name.clone(),
            rotation: options.rotation,
            max_file_size: options.max_file_size_bytes,
            live: None,
            os_log: options.os_log,
            lost: None,
        };
        let (requests, queue) = mpsc::unbounded_channel();
        spawn_local(serve(store, queue));
        let backend = Self {
            requests,
            directory,
            limit: options.write_timeout.unwrap_or_default().max(IO_TIMEOUT),
        };
        backend.ask(Request::Open).await?;
        Ok(backend)
    }

    fn ask<T: Send + 'static>(
        &self,
        request: impl FnOnce(Reply<T>) -> Request,
    ) -> BackendFuture<'static, Result<T, LoggingError>> {
        let (reply, answer) = oneshot::channel();
        let sent = self.requests.send(request(reply)).is_ok();
        let limit = self.limit;
        Box::pin(async move {
            if !sent {
                return Err(LoggingError::new(ErrorKind::Cancelled));
            }
            match deadline::within(limit, answer).await {
                Some(answered) => {
                    answered.unwrap_or_else(|_| Err(LoggingError::new(ErrorKind::Cancelled)))
                }
                None => Err(LoggingError::new(ErrorKind::Timeout)),
            }
        })
    }
}

impl Backend for NativeBackend {
    fn append(&self, entry: &LogEntry) -> BackendFuture<'_, Result<(), LoggingError>> {
        let entry = entry.clone();
        self.ask(|reply| Request::Append(entry, reply))
    }

    fn flush(&self) -> BackendFuture<'_, Result<(), LoggingError>> {
        self.ask(Request::Flush)
    }

    fn remove_all(&self, names: &[String]) -> BackendFuture<'_, Result<(), LoggingError>> {
        let names = names.to_vec();
        self.ask(|reply| Request::Remove(names, reply))
    }

    fn files(&self) -> BackendFuture<'_, Result<Vec<FileStat>, LoggingError>> {
        self.ask(Request::Files)
    }

    fn directory(&self) -> BackendFuture<'_, Result<String, LoggingError>> {
        let directory = self.directory.clone();
        Box::pin(async move { Ok(directory) })
    }

    fn read(&self, name: &str) -> BackendFuture<'_, Result<String, LoggingError>> {
        let name = name.to_owned();
        self.ask(|reply| Request::Read(name, reply))
    }
}

struct Held(Option<Function>);

impl Drop for Held {
    fn drop(&mut self) {
        if let Some(release) = &self.0 {
            let _ = Reflect::apply(release, &JsValue::NULL, &Array::new());
        }
    }
}

// why: a writable replaces the whole file when it closes, so writers in every tab take turns.
async fn exclusive(name: &str) -> Held {
    let locks = member(&member(&js_sys::global(), "navigator"), "locks");
    let Ok(request) = member(&locks, "request").dyn_into::<Function>() else {
        return Held(None);
    };
    let mut release = None;
    let held = Promise::new(&mut |resolve, _| release = Some(resolve));
    let granted = Promise::new(&mut |granted, reject| {
        let held = JsValue::from(held.clone());
        let callback = Closure::once_into_js(move |_: JsValue| {
            let _ = Reflect::apply(&granted, &JsValue::NULL, &Array::new());
            held
        });
        let arguments = Array::of2(&JsValue::from_str(name), &callback);
        if let Err(error) = Reflect::apply(&request, &locks, &arguments) {
            let _ = Reflect::apply(&reject, &JsValue::NULL, &Array::of1(&error));
        }
    });
    match wait(granted).await {
        Ok(_) => Held(release),
        Err(_) => Held(None),
    }
}

async fn serve(mut store: Store, mut queue: mpsc::UnboundedReceiver<Request>) {
    while let Some(request) = queue.recv().await {
        match request {
            Request::Open(reply) => {
                let _ = reply.send(store.directory().await.map(|_| ()));
            }
            Request::Append(entry, reply) => {
                if store.os_log {
                    console(&store.prefix, &entry);
                }
                let held = exclusive(&store.lock_name()).await;
                let written = store.append(&entry).await;
                drop(held);
                if let Err(Err(error)) = reply.send(written) {
                    store.lost = Some(error);
                }
            }
            Request::Flush(reply) => {
                let _ = reply.send(store.lost.take().map_or(Ok(()), Err));
            }
            Request::Remove(names, reply) => {
                let held = exclusive(&store.lock_name()).await;
                let removed = store.remove(&names).await;
                drop(held);
                let _ = reply.send(removed);
            }
            Request::Files(reply) => {
                let _ = reply.send(store.files().await);
            }
            Request::Read(name, reply) => {
                let _ = reply.send(store.read(&name).await);
            }
        }
    }
}

fn console(tag: &str, entry: &LogEntry) {
    let text = format!("{tag}: {}", entry.message);
    match entry.level {
        Level::Debug => console_debug(&text),
        Level::Info => console_info(&text),
        Level::Warning => console_warn(&text),
        Level::Error => console_error(&text),
    }
}

fn failure(value: JsValue) -> LoggingError {
    let name = value
        .dyn_ref::<DomException>()
        .map(DomException::name)
        .unwrap_or_default();
    LoggingError::new(match name.as_str() {
        "QuotaExceededError" => ErrorKind::DiskFull,
        "NotAllowedError" | "SecurityError" | "NoModificationAllowedError" => {
            ErrorKind::PermissionDenied
        }
        "NotFoundError" => ErrorKind::NotFound,
        _ => ErrorKind::Backend,
    })
}

async fn wait(promise: impl Into<JsValue>) -> Result<JsValue, LoggingError> {
    JsFuture::from(promise.into().unchecked_into::<Promise>())
        .await
        .map_err(failure)
}

fn member(value: &JsValue, name: &str) -> JsValue {
    Reflect::get(value, &JsValue::from_str(name)).unwrap_or(JsValue::UNDEFINED)
}

async fn text_of(blob: &web_sys::Blob) -> Result<String, LoggingError> {
    Ok(wait(blob.text()).await?.as_string().unwrap_or_default())
}

async fn file_of(handle: &FileSystemFileHandle) -> Result<File, LoggingError> {
    Ok(wait(handle.get_file()).await?.unchecked_into())
}

async fn written_here(file: &File) -> Result<bool, LoggingError> {
    let head = file
        .slice_with_f64_and_f64(0.0, naming::HEAD_BYTES as f64)
        .map_err(failure)?;
    Ok(naming::written_here(text_of(&head).await?.as_bytes()))
}

impl Store {
    fn lock_name(&self) -> String {
        format!("nsh-logging:{}/{}", self.path.join("/"), self.prefix)
    }

    async fn directory(&self) -> Result<FileSystemDirectoryHandle, LoggingError> {
        let storage = member(&member(&js_sys::global(), "navigator"), "storage");
        if !storage.is_object() || !member(&storage, "getDirectory").is_function() {
            return Err(LoggingError::new(ErrorKind::NotAvailable));
        }
        let storage: StorageManager = storage.unchecked_into();
        let mut directory: FileSystemDirectoryHandle =
            wait(storage.get_directory()).await?.unchecked_into();
        for segment in &self.path {
            let options = FileSystemGetDirectoryOptions::new();
            options.set_create(true);
            directory = wait(directory.get_directory_handle_with_options(segment, &options))
                .await?
                .unchecked_into();
        }
        Ok(directory)
    }

    async fn entries(&self) -> Result<Vec<(String, FileSystemFileHandle)>, LoggingError> {
        let iterator = self.directory().await?.entries();
        let mut entries = Vec::new();
        loop {
            let next = wait(iterator.next().map_err(failure)?).await?;
            if member(&next, "done").as_bool().unwrap_or(true) {
                return Ok(entries);
            }
            let pair = Array::from(&member(&next, "value"));
            let handle = pair.get(1);
            if let Some(name) = pair.get(0).as_string()
                && member(&handle, "kind").as_string().as_deref() == Some("file")
                && naming::parse(&self.prefix, &name).is_some()
            {
                entries.push((name, handle.unchecked_into()));
            }
        }
    }

    async fn files(&self) -> Result<Vec<FileStat>, LoggingError> {
        let mut files = Vec::new();
        for (name, handle) in self.entries().await? {
            let file = file_of(&handle).await?;
            if !written_here(&file).await? {
                continue;
            }
            files.push(FileStat {
                name,
                size: file.size() as u64,
                modified: UNIX_EPOCH + Duration::from_millis(file.last_modified() as u64),
            });
        }
        files.sort_by(|a, b| {
            a.modified
                .cmp(&b.modified)
                .then_with(|| a.name.cmp(&b.name))
        });
        Ok(files)
    }

    async fn append(&mut self, entry: &LogEntry) -> Result<(), LoggingError> {
        let mut line = format_line(entry);
        line.push('\n');
        let secs = (js_sys::Date::now() / 1000.0) as i64;
        let stamp = naming::stamp(self.rotation, secs);
        let mut roll = match &self.live {
            Some((live, roll)) if *live == stamp => *roll,
            _ => {
                let mut highest = 0;
                for (name, _) in self.entries().await? {
                    if let Some(parsed) = naming::parse(&self.prefix, &name)
                        && parsed.stamp == stamp
                    {
                        highest = highest.max(parsed.roll.min(ROLL_LIMIT));
                    }
                }
                highest
            }
        };
        let directory = self.directory().await?;
        let create = FileSystemGetFileOptions::new();
        create.set_create(true);
        loop {
            let name = naming::file_name(&self.prefix, stamp.as_deref(), roll);
            let handle: FileSystemFileHandle =
                wait(directory.get_file_handle_with_options(&name, &create))
                    .await?
                    .unchecked_into();
            let file = file_of(&handle).await?;
            let size = file.size();
            let fits = self
                .max_file_size
                .is_none_or(|cap| size == 0.0 || size as u64 + line.len() as u64 <= cap);
            if fits && (size == 0.0 || written_here(&file).await?) {
                if !member(&handle, "createWritable").is_function() {
                    return Err(LoggingError::new(ErrorKind::NotAvailable));
                }
                let keep = FileSystemCreateWritableOptions::new();
                keep.set_keep_existing_data(true);
                let stream: FileSystemWritableFileStream =
                    wait(handle.create_writable_with_options(&keep))
                        .await?
                        .unchecked_into();
                wait(stream.seek_with_f64(size).map_err(failure)?).await?;
                wait(stream.write_with_str(&line).map_err(failure)?).await?;
                wait(stream.close()).await?;
                self.live = Some((stamp, roll));
                return Ok(());
            }
            if roll >= ROLL_LIMIT {
                return Err(LoggingError::new(ErrorKind::Backend));
            }
            roll += 1;
        }
    }

    fn confine(&self, name: &str) -> Result<(), LoggingError> {
        if naming::is_single_name(name) && naming::parse(&self.prefix, name).is_some() {
            Ok(())
        } else {
            Err(LoggingError::new(ErrorKind::InvalidArgument))
        }
    }

    async fn remove(&mut self, names: &[String]) -> Result<(), LoggingError> {
        for name in names {
            self.confine(name)?;
        }
        let directory = self.directory().await?;
        for (name, handle) in self.entries().await? {
            if names.contains(&name) && written_here(&file_of(&handle).await?).await? {
                wait(directory.remove_entry(&name)).await?;
                self.live = None;
            }
        }
        Ok(())
    }

    async fn read(&self, name: &str) -> Result<String, LoggingError> {
        self.confine(name)?;
        for (candidate, handle) in self.entries().await? {
            if candidate == name {
                let file = file_of(&handle).await?;
                if written_here(&file).await? {
                    return text_of(&file).await;
                }
            }
        }
        Err(LoggingError::new(ErrorKind::NotFound))
    }
}
