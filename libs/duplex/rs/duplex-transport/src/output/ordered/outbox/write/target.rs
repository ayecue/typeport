use duplex_strategy::Bundle;

use crate::frame::Route;

#[derive(Clone, Copy)]
pub struct FrameTarget {
    pub route: Route,
    pub bundle: Bundle,
    pub minor: u16,
    pub limit: usize,
}
