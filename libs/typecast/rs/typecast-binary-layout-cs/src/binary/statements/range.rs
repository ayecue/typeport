use typecast_cs::CsRequirementBuilder;
use typedef_cs::CsNumber;
use typedef_schema::NumberKind;

use super::BinaryStatementBuilder;

impl BinaryStatementBuilder<'_, '_> {
    pub(super) fn generate_range_check(
        side: &str,
        kind: NumberKind,
        value: &str,
        bounds: &(String, String),
    ) -> String {
        let range = CsRequirementBuilder::map_range_type(kind);
        let csharp = kind.to_cs_type();
        let check = format!(
            "{side}.ValidateRange(({range}){value}, {}, {})",
            bounds.0, bounds.1
        );

        if csharp == range {
            check
        } else {
            format!("({csharp}){check}")
        }
    }
}
