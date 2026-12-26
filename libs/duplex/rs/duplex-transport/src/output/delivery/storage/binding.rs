use duplex_strategy::{BindingId, Bundle};

#[derive(Clone, Copy)]
pub(in crate::output::delivery) struct Binding {
    pub(in crate::output::delivery) id: BindingId,
    pub(in crate::output::delivery) owner: usize,
    pub(in crate::output::delivery) bundle: Bundle,
    pub(in crate::output::delivery) limit: usize,
}
