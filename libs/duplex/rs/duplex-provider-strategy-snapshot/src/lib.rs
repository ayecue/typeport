mod binding;
mod submissions;

pub use binding::SnapshotExt;
pub use duplex_strategy_snapshot::{
    SnapshotLimits, SnapshotOptions, SnapshotStats, SnapshotStrategy,
};
pub use submissions::ProviderSnapshotBinding;

#[cfg(test)]
#[path = "tests/lib.rs"]
mod tests;
