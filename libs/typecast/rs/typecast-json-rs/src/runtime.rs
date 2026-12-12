use typedef_rs::RuntimeItem;

pub const TYPECAST_JSON: &str = "typecast_json";
pub const JSON: RuntimeItem = RuntimeItem::import(TYPECAST_JSON, "", "Json");
pub const JSON_READER: RuntimeItem = RuntimeItem::import(TYPECAST_JSON, "", "JsonReader");
pub const JSON_WRITER: RuntimeItem = RuntimeItem::import(TYPECAST_JSON, "", "JsonWriter");
pub const JSON_STRUCT: RuntimeItem = RuntimeItem::import(TYPECAST_JSON, "", "JsonStruct");
pub const JSON_KEY: RuntimeItem = RuntimeItem::import(TYPECAST_JSON, "", "JsonKey");
pub const JSON_OFFSET: RuntimeItem = RuntimeItem::import(TYPECAST_JSON, "", "JsonOffset");
pub const JSON_ERROR: RuntimeItem = RuntimeItem::path(TYPECAST_JSON, "", "Error");
pub const JSON_ENCODE_FAILURE: RuntimeItem = RuntimeItem::path(TYPECAST_JSON, "", "EncodeFailure");
pub const JSON_DECODE_FAILURE: RuntimeItem = RuntimeItem::path(TYPECAST_JSON, "", "DecodeFailure");
