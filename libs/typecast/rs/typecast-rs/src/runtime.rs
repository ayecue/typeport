use typedef_rs::RuntimeItem;

pub const TYPECAST_CORE: &str = "typecast_core";
pub const TYPECAST_ENCODE: RuntimeItem = RuntimeItem::import(TYPECAST_CORE, "", "Encode");
pub const TYPECAST_DECODE: RuntimeItem = RuntimeItem::import(TYPECAST_CORE, "", "Decode");
pub const TYPECAST_VALIDATED_DECODE: RuntimeItem =
    RuntimeItem::import(TYPECAST_CORE, "", "ValidatedDecode");
pub const TYPECAST_BORROW_DECODE: RuntimeItem =
    RuntimeItem::import(TYPECAST_CORE, "", "BorrowDecode");
pub const TYPECAST_CODEC: RuntimeItem = RuntimeItem::import(TYPECAST_CORE, "", "Codec");
pub const TYPECAST_STRING_LAYOUT: RuntimeItem =
    RuntimeItem::import(TYPECAST_CORE, "", "StringLayout");
pub const TYPECAST_IMPORT_MINOR_MAPPING: RuntimeItem =
    RuntimeItem::import(TYPECAST_CORE, "", "ImportMinorMapping");
