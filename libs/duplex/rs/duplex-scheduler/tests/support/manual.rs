use std::task::{Context, Waker};

pub struct SleepProbe;

impl SleepProbe {
    pub fn is_ready(future: &mut (impl Future<Output = ()> + Unpin)) -> bool {
        std::pin::Pin::new(future)
            .poll(&mut Context::from_waker(Waker::noop()))
            .is_ready()
    }
}
