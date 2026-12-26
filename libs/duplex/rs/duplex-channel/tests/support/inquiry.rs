#[rustfmt::skip]
#[path = "inquiry/inquiry_v1_client.generated.rs"]
pub mod inquiry_v1_client;
#[rustfmt::skip]
#[path = "inquiry/inquiry_v1_provider.generated.rs"]
pub mod inquiry_v1_provider;
#[rustfmt::skip]
#[path = "inquiry/inquiry_v1_provider_migration.generated.rs"]
pub mod inquiry_v1_provider_migration;
#[rustfmt::skip]
#[path = "inquiry/inquiry_v2_provider.generated.rs"]
pub mod inquiry_v2_provider;
#[rustfmt::skip]
#[path = "inquiry/inquiry_v2_provider_migration.generated.rs"]
pub mod inquiry_v2_provider_migration;
#[rustfmt::skip]
#[path = "inquiry/inquiry_v3_provider.generated.rs"]
pub mod inquiry_v3_provider;

use inquiry_v1_provider_migration::InquiryMigration1;
use inquiry_v2_provider_migration::InquiryMigration2;

pub struct First;

impl InquiryMigration1 for First {}

pub struct Second;

impl InquiryMigration2 for Second {}

#[derive(Clone, Default)]
pub struct CountConversions(pub std::rc::Rc<std::cell::Cell<usize>>);

impl InquiryMigration2 for CountConversions {
    fn migrate_confirm(
        &self,
        message: inquiry_v3_provider::Confirm,
    ) -> Result<inquiry_v2_provider::Confirm, duplex_core::ErrorCode> {
        self.0.set(self.0.get() + 1);

        Ok(inquiry_v2_provider::Confirm {
            value: message.value,
        })
    }
}
