use typecast_cs::CsRequirementBuilder;
use typedef_schema::Length;

use super::{BinaryStatementBuilder, READER, WRITER};

impl BinaryStatementBuilder<'_, '_> {
    pub(super) fn write_length(length: &str, requirement: Length) -> String {
        if requirement.is_any() {
            format!("{WRITER}.WriteLength({length});")
        } else {
            format!(
                "{WRITER}.WriteValidatedLength({length}, {});",
                CsRequirementBuilder::create_length_arguments(requirement)
            )
        }
    }

    pub(super) fn read_length(requirement: Length) -> String {
        if requirement.is_any() {
            format!("{READER}.ReadLength()")
        } else {
            format!(
                "{READER}.ReadValidatedLength({})",
                CsRequirementBuilder::create_length_arguments(requirement)
            )
        }
    }
}
