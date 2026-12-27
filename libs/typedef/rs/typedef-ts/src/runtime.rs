use crate::RuntimeSymbol;
use crate::declarations::BODY_KEY;
use crate::declarations::metadata::{FIELD_METADATA_TYPE, MEMBER_METADATA_TYPE, TAG_TYPE};

pub const TYPEDEF_CORE: &str = "@typeport/typedef-core";

pub const BODY_SYMBOL: RuntimeSymbol = RuntimeSymbol::new_value(TYPEDEF_CORE, BODY_KEY);
pub const PATTERN_SYMBOL: RuntimeSymbol = RuntimeSymbol::new_value(TYPEDEF_CORE, "Pattern");
pub const VALUE_KIND_SYMBOL: RuntimeSymbol = RuntimeSymbol::new_value(TYPEDEF_CORE, "ValueKind");
pub const TAG_SYMBOL: RuntimeSymbol = RuntimeSymbol::new_type_only(TYPEDEF_CORE, TAG_TYPE);
pub const FIELD_METADATA_SYMBOL: RuntimeSymbol =
    RuntimeSymbol::new_type_only(TYPEDEF_CORE, FIELD_METADATA_TYPE);
pub const MEMBER_METADATA_SYMBOL: RuntimeSymbol =
    RuntimeSymbol::new_type_only(TYPEDEF_CORE, MEMBER_METADATA_TYPE);
