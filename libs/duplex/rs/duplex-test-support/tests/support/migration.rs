use duplex_core::ErrorCode;
use duplex_test_support::fixtures::migration::CalculationMigration1;
use duplex_test_support::fixtures::{calculator_provider as v1, calculator_v2_provider as v2};
use typedef_core::MigrationError;

pub struct LimitedCalculator;

impl CalculationMigration1 for LimitedCalculator {
    fn migrate_add(&self, _: v1::Add) -> Result<v2::Add<'static>, ErrorCode> {
        Err(ErrorCode::Overload)
    }

    fn down_quotient(&self, _: v2::Quotient) -> Result<v1::Quotient, MigrationError> {
        Err(MigrationError::new("unsupported quotient"))
    }
}
