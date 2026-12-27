pub use duplex_test_support::fixtures::inquiry::{
    inquiry_v1_client, inquiry_v1_provider_migration, inquiry_v2_provider,
    inquiry_v2_provider_migration, inquiry_v3_provider,
};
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
