use duplex_core::ErrorCode;

pub use super::calculator_provider_migration::*;
use super::{calculator_provider as v1, calculator_v2_provider as v2};

pub struct Upgrade;

impl CalculationMigration1 for Upgrade {
    fn migrate_add(&self, message: v1::Add) -> Result<v2::Add<'static>, ErrorCode> {
        Ok(v2::Add {
            terms: vec![message.a, message.b].into(),
        })
    }
}
