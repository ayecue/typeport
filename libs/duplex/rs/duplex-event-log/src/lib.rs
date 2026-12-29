mod event;
mod reader;
mod recorder;

pub use duplex_transport::EventKind;
pub use event::{LogEvent, LogLevel};
pub use reader::{EventLogExt, LogReader};
pub use recorder::{EventLogOptions, InvalidLogCapacity};
