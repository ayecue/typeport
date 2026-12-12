use typecast_binary_layout::FlagWidth;
use typecast_binary_layout_ts::BinaryLayoutCodec;

pub const WRITER_TYPE: &str = "BinaryWriter";
pub const READER_TYPE: &str = "BinaryReader";
pub const TYPECAST_BINARY: &str = "@typeport/typecast-binary";

pub struct Binary;

impl BinaryLayoutCodec for Binary {
    fn runtime_package(&self) -> &'static str {
        TYPECAST_BINARY
    }

    fn reader_type(&self) -> &'static str {
        READER_TYPE
    }

    fn writer_type(&self) -> &'static str {
        WRITER_TYPE
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::BYTE
    }

    fn flags_write_method(&self) -> &'static str {
        "writeByte"
    }

    fn presence_write_method(&self) -> &'static str {
        "writeByte"
    }
}
