use proc_macro2::TokenStream as TokenStream2;
use typecast_binary_layout::FlagWidth;
use typedef_rs::{RuntimeImportTable, RuntimeItem, RuntimeRef};

#[derive(Debug, Clone, Copy)]
pub struct CodecItemTable {
    pub codec: RuntimeItem,
    pub reader: RuntimeItem,
    pub writer: RuntimeItem,
    pub error: RuntimeItem,
    pub encode_failure: RuntimeItem,
    pub decode_failure: RuntimeItem,
}

#[derive(Debug, Clone, Copy)]
pub struct CodecRefTable<'t> {
    pub codec: RuntimeRef<'t>,
    pub reader: RuntimeRef<'t>,
    pub writer: RuntimeRef<'t>,
    pub error: RuntimeRef<'t>,
    pub encode_failure: RuntimeRef<'t>,
    pub decode_failure: RuntimeRef<'t>,
}

impl CodecItemTable {
    #[must_use]
    pub fn bind(self, runtime: &RuntimeImportTable) -> CodecRefTable<'_> {
        CodecRefTable {
            codec: runtime.item(self.codec),
            reader: runtime.item(self.reader),
            writer: runtime.item(self.writer),
            error: runtime.item(self.error),
            encode_failure: runtime.item(self.encode_failure),
            decode_failure: runtime.item(self.decode_failure),
        }
    }
}

pub trait BinaryLayoutCodec {
    fn runtime_crate(&self) -> &'static str;

    /// The writer supports scoped output through `append` and `start_append`.
    fn supports_append(&self) -> bool {
        false
    }

    fn items(&self) -> CodecItemTable;

    fn flag_width(&self) -> FlagWidth;

    fn generate_flag_units(&self, count: usize) -> TokenStream2;

    /// A flag unit's mask, typed as the units of `generate_flag_units`.
    fn generate_flag_mask(&self, mask: u16) -> TokenStream2;

    fn generate_flags_write(&self) -> TokenStream2;
}
