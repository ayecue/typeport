use std::rc::Rc;

use super::Endpoint;
use crate::definition::Role;

pub(super) struct Registration {
    pub(super) channel: u32,
    pub(super) role: Role,
    pub(super) endpoint: Rc<dyn Endpoint>,
}
