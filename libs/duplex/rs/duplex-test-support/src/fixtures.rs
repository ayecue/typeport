mod adder;
mod directory;
pub mod inquiry;
mod jobs;
pub mod migration;
#[cfg(feature = "tokio")]
mod service;
mod streams;
mod work;

pub use adder::Adder;
pub use directory::Directory;
pub use jobs::{jobs_client, jobs_provider};
#[cfg(feature = "tokio")]
pub use service::CalculatorService;
pub use streams::CalculatorStreamFixture;
pub use work::{work_client, work_provider};

#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/schema/units.generated.rs"]
pub mod units;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/measure/provider.generated.rs"]
pub mod measure_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/schema/releases.generated.rs"]
pub mod releases;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/hooks/provider.generated.rs"]
pub mod hooks_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/hooks/client.generated.rs"]
pub mod hooks_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator/provider.generated.rs"]
pub mod calculator_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator/client.generated.rs"]
pub mod calculator_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/tracking/client.generated.rs"]
pub mod tracking_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/tracking/provider.generated.rs"]
pub mod tracking_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/explorer/client.generated.rs"]
pub mod explorer_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/explorer/provider.generated.rs"]
pub mod explorer_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/inventory/provider.generated.rs"]
pub mod inventory_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/inventory/v2_provider.generated.rs"]
pub mod inventory_v2_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/inventory/provider_migration.generated.rs"]
pub mod inventory_provider_migration;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator/v2_provider.generated.rs"]
pub mod calculator_v2_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/calculator/provider_migration.generated.rs"]
mod calculator_provider_migration;

#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/login/provider.generated.rs"]
pub mod login_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/login/client.generated.rs"]
pub mod login_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/vault/provider.generated.rs"]
pub mod vault_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/vault/client.generated.rs"]
pub mod vault_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/legacy/provider.generated.rs"]
pub mod legacy_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/legacy/client.generated.rs"]
pub mod legacy_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/tags/sensor_provider.generated.rs"]
pub mod sensor_provider;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/tags/sensor_client.generated.rs"]
pub mod sensor_client;
#[rustfmt::skip]
#[warn(clippy::pedantic, reason = "generated code passes pedantic without the workspace's allowances")]
#[path = "fixtures/schema/layouts.generated.rs"]
pub mod layouts;
