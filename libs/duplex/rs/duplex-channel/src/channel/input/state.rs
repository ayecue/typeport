use super::{ControlInput, FragmentInput};

#[derive(Default)]
pub(in crate::channel) struct SessionInput {
    pub(in crate::channel) fragments: FragmentInput,
    pub(in crate::channel) controls: ControlInput,
}
