use typecast_binary_layout::FlagWidth;
use typedef_ts::RuntimeSymbol;

pub trait BinaryLayoutCodec {
    fn runtime_package(&self) -> &'static str;

    fn reader_type(&self) -> &'static str;

    fn writer_type(&self) -> &'static str;

    fn flag_width(&self) -> FlagWidth;

    fn flags_write_method(&self) -> &'static str;

    fn presence_write_method(&self) -> &'static str;

    fn create_reader_symbol(&self) -> RuntimeSymbol {
        RuntimeSymbol::new_value(self.runtime_package(), self.reader_type())
    }

    fn create_writer_symbol(&self) -> RuntimeSymbol {
        RuntimeSymbol::new_value(self.runtime_package(), self.writer_type())
    }
}
