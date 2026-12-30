use duplex_core::ErrorCode;
use duplex_test_support::fixtures::inventory_provider_migration::InventoryMigration1;
use duplex_test_support::fixtures::migration::CalculationMigration1;
use duplex_test_support::fixtures::{
    calculator_provider as v1, calculator_v2_provider as v2, inventory_provider as inventory_v1,
    inventory_v2_provider as inventory_v2,
};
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

pub struct InventoryMigration;

impl InventoryMigration1 for InventoryMigration {
    fn up_change_moved_origin(
        &self,
        shelf: &String,
        id: &u32,
    ) -> Result<inventory_v2::Origin, MigrationError> {
        Ok(inventory_v2::Origin {
            shelf: format!("moved {shelf}"),
            region: format!("region {id}"),
        })
    }

    fn up_shipment_origin(
        &self,
        value: &inventory_v1::Shipment,
    ) -> Result<inventory_v2::Origin, MigrationError> {
        Ok(inventory_v2::Origin {
            shelf: format!("shipped {}", value.shelf),
            region: format!("region {}", value.id),
        })
    }

    fn down_parcel_place(
        &self,
        value: &inventory_v2::Parcel,
    ) -> Result<inventory_v1::Place, MigrationError> {
        Ok(inventory_v1::Place {
            shelf: format!("returned {}", value.shelf),
            labels: vec!["parcel".to_owned()],
            sizes: vec![value.id],
        })
    }
}
