use super::FragmentMark;
use crate::keys::{EndpointId, WorkToken};

pub(super) enum OrderedEntry {
    Mark(FragmentMark),
    Work(EndpointId, WorkToken),
}
