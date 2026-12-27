use std::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll, Waker},
    time::Duration,
};

type Slot = Arc<Mutex<Option<Waker>>>;

pub(crate) async fn within<F: Future>(limit: Duration, future: F) -> Option<F::Output> {
    let mut future = pin!(future);
    let mut delay = pin!(Delay::new(limit));
    poll_fn(move |context| {
        if let Poll::Ready(output) = future.as_mut().poll(context) {
            return Poll::Ready(Some(output));
        }
        delay.as_mut().poll(context).map(|()| None)
    })
    .await
}

struct Delay {
    limit: Duration,
    at: Option<clock::Instant>,
    slot: Slot,
}

impl Delay {
    fn new(limit: Duration) -> Self {
        Self {
            limit,
            at: None,
            slot: Slot::default(),
        }
    }
}

impl Future for Delay {
    type Output = ();

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<()> {
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(context.waker().clone());
        match self.at {
            Some(at) if clock::reached(at) => Poll::Ready(()),
            Some(_) => Poll::Pending,
            None => {
                self.at = Some(clock::wake_after(self.limit, &self.slot));
                Poll::Pending
            }
        }
    }
}

fn wake(slot: &Slot) {
    let waker = slot.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(waker) = waker {
        waker.wake();
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod clock {
    use std::{
        collections::BTreeMap,
        sync::{Arc, OnceLock, Weak, mpsc},
        thread,
        time::Duration,
    };

    use super::{Slot, wake};

    pub(super) use std::time::Instant;

    const FAR: Duration = Duration::from_secs(60 * 60 * 24 * 365);

    type Alarm = (Instant, Weak<std::sync::Mutex<Option<std::task::Waker>>>);

    pub(super) fn reached(at: Instant) -> bool {
        Instant::now() >= at
    }

    pub(super) fn wake_after(limit: Duration, slot: &Slot) -> Instant {
        let now = Instant::now();
        let at = now.checked_add(limit.min(FAR)).unwrap_or(now);
        let _ = timer().send((at, Arc::downgrade(slot)));
        at
    }

    fn timer() -> &'static mpsc::Sender<Alarm> {
        static TIMER: OnceLock<mpsc::Sender<Alarm>> = OnceLock::new();
        TIMER.get_or_init(|| {
            let (sender, receiver) = mpsc::channel::<Alarm>();
            let _ = thread::Builder::new()
                .name("nsh-logging-timer".to_owned())
                .spawn(move || run(&receiver));
            sender
        })
    }

    fn run(receiver: &mpsc::Receiver<Alarm>) {
        let mut alarms = BTreeMap::new();
        let mut sequence = 0_u64;
        loop {
            let now = Instant::now();
            while let Some(entry) = alarms.first_entry() {
                let &(at, _) = entry.key();
                if at > now {
                    break;
                }
                let slot: Weak<std::sync::Mutex<Option<std::task::Waker>>> = entry.remove();
                if let Some(slot) = slot.upgrade() {
                    wake(&slot);
                }
            }
            let next = alarms
                .keys()
                .next()
                .map_or(FAR, |&(at, _)| at.saturating_duration_since(now));
            match receiver.recv_timeout(next) {
                Ok((at, slot)) => {
                    sequence += 1;
                    alarms.insert((at, sequence), slot);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
            if alarms.len() > 1024 {
                alarms.retain(|_, slot| slot.strong_count() > 0);
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod clock {
    use std::{sync::Arc, time::Duration};

    use wasm_bindgen::prelude::*;

    use super::{Slot, wake};

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_name = setTimeout)]
        fn set_timeout(callback: &JsValue, milliseconds: i32);
    }

    pub(super) type Instant = f64;

    pub(super) fn reached(at: Instant) -> bool {
        js_sys::Date::now() >= at
    }

    pub(super) fn wake_after(limit: Duration, slot: &Slot) -> Instant {
        let milliseconds = limit.as_millis().min(i32::MAX as u128) as i32;
        let at = js_sys::Date::now() + f64::from(milliseconds);
        let slot = Arc::downgrade(slot);
        let callback = Closure::once_into_js(move || {
            if let Some(slot) = slot.upgrade() {
                wake(&slot);
            }
        });
        set_timeout(&callback, milliseconds);
        at
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::future::{pending, ready};

    use super::*;

    #[tokio::test]
    async fn a_future_that_never_resolves_times_out_and_a_ready_one_does_not() {
        let limit = Duration::from_millis(20);
        assert_eq!(within(limit, pending::<u8>()).await, None);
        assert_eq!(within(limit, ready(7)).await, Some(7));
    }
}
