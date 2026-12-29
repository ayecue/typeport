pub(super) type Call<S> = Box<dyn FnOnce(&mut S) + Send>;

/// A call waiting for the handler thread: the closure that runs there, and whether its exchange has completed meanwhile.
pub(super) struct Job<S: 'static> {
    pub(super) call: Call<S>,
    pub(super) is_complete: Box<dyn Fn() -> bool>,
}
