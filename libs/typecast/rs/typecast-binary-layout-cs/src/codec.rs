use typecast_binary_layout::FlagWidth;

pub trait BinaryLayoutCodec {
    /// The namespace of `EncodeException` and `EncodeFailure`.
    fn error_path(&self) -> &'static str;

    fn reader_path(&self) -> &'static str;

    fn writer_path(&self) -> &'static str;

    fn flag_width(&self) -> FlagWidth;

    fn format_flags_write(&self, flags: Option<&str>) -> String;

    fn format_presence_write(&self, present: bool) -> String;

    fn reader_parameter(&self) -> String {
        format!("global::{} reader", self.reader_path())
    }

    fn writer_parameter(&self) -> String {
        format!("global::{} writer", self.writer_path())
    }
}
