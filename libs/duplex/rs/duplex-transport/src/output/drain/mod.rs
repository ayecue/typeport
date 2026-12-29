mod registry;
mod waiter;

pub(in crate::output) use registry::DrainRegistry;
pub(crate) use waiter::Drain;
