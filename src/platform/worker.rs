use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, TrySendError},
    },
    thread,
    time::Duration,
};

use tokio::sync::oneshot;

use crate::{
    backend::BackendFuture,
    deadline,
    error::{ErrorKind, LoggingError},
};

const QUEUE: usize = 1024;
const CLOSE_TIMEOUT: Duration = Duration::from_secs(1);

type Job<S> = Box<dyn FnOnce(&mut Option<S>) + Send>;

pub(crate) struct Worker<S> {
    jobs: Option<mpsc::SyncSender<Job<S>>>,
    finished: Mutex<mpsc::Receiver<()>>,
    unreported: Arc<Mutex<Option<LoggingError>>>,
    limit: Duration,
}

impl<S: 'static> Worker<S> {
    pub(crate) fn start(limit: Duration) -> Result<Self, LoggingError> {
        let (jobs, queue) = mpsc::sync_channel::<Job<S>>(QUEUE);
        let (alive, finished) = mpsc::channel::<()>();
        thread::Builder::new()
            .name("nsh-logging".to_owned())
            .spawn(move || {
                let _alive = alive;
                let mut state = None;
                while let Ok(job) = queue.recv() {
                    job(&mut state);
                }
            })
            .map_err(LoggingError::from_io)?;
        Ok(Self {
            jobs: Some(jobs),
            finished: Mutex::new(finished),
            unreported: Arc::default(),
            limit,
        })
    }

    pub(crate) fn run<T: Send + 'static>(
        &self,
        job: impl FnOnce(&mut Option<S>) -> Result<T, LoggingError> + Send + 'static,
    ) -> BackendFuture<'static, Result<T, LoggingError>> {
        let (reply, answer) = oneshot::channel();
        let unreported = Arc::clone(&self.unreported);
        let job: Job<S> = Box::new(move |state| {
            if let Err(Err(error)) = reply.send(job(state)) {
                *unreported.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
            }
        });
        let queued = match &self.jobs {
            Some(jobs) => jobs.try_send(job).map_err(|error| match error {
                TrySendError::Full(_) => LoggingError::new(ErrorKind::Timeout),
                TrySendError::Disconnected(_) => LoggingError::new(ErrorKind::Cancelled),
            }),
            None => Err(LoggingError::new(ErrorKind::Cancelled)),
        };
        let limit = self.limit;
        Box::pin(async move {
            queued?;
            match deadline::within(limit, answer).await {
                Some(Ok(result)) => result,
                Some(Err(_stopped)) => Err(LoggingError::new(ErrorKind::Cancelled)),
                None => Err(LoggingError::new(ErrorKind::Timeout)),
            }
        })
    }

    pub(crate) fn unreported(&self) -> Arc<Mutex<Option<LoggingError>>> {
        Arc::clone(&self.unreported)
    }
}

impl<S> Drop for Worker<S> {
    fn drop(&mut self) {
        self.jobs = None;
        let finished = self.finished.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = finished.recv_timeout(CLOSE_TIMEOUT);
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;

    #[test]
    fn work_runs_on_its_own_thread_and_never_on_the_caller() {
        let worker: Worker<()> = Worker::start(Duration::from_secs(5)).unwrap();
        let (release, held) = mpsc::channel::<()>();
        let caller = thread::current().id();
        let mut future = worker.run(move |_| {
            let _ = held.recv_timeout(Duration::from_secs(5));
            Ok(thread::current().id() == caller)
        });
        let mut context = Context::from_waker(Waker::noop());
        assert!(future.as_mut().poll(&mut context).is_pending());
        release.send(()).unwrap();
        loop {
            if let Poll::Ready(on_caller) = future.as_mut().poll(&mut context) {
                assert!(!on_caller.unwrap());
                break;
            }
            thread::yield_now();
        }
    }

    #[tokio::test]
    async fn a_stuck_job_times_out_and_its_later_failure_is_kept() {
        let mut worker: Worker<()> = Worker::start(Duration::from_millis(20)).unwrap();
        let (release, held) = mpsc::channel::<()>();
        let stuck = worker.run(move |_| {
            let _ = held.recv_timeout(Duration::from_secs(5));
            Err::<(), _>(LoggingError::new(ErrorKind::DiskFull))
        });
        assert_eq!(stuck.await.unwrap_err().kind(), ErrorKind::Timeout);
        release.send(()).unwrap();
        worker.limit = Duration::from_secs(5);
        worker.run(|_| Ok(())).await.unwrap();
        let kept = worker.unreported().lock().unwrap().take();
        assert_eq!(kept.map(|error| error.kind()), Some(ErrorKind::DiskFull));
    }
}
