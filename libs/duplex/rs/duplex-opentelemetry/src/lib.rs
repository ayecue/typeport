mod attribute;
mod metrics;
mod request;

use attribute::Attribute;
pub use metrics::Metrics;
pub use request::{RequestDirection, RequestSpan};

pub const SCOPE: &str = "typeport.duplex";
