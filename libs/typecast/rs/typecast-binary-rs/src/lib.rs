use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typecast_binary_layout::FlagWidth;
use typecast_binary_layout_rs::{BinaryLayoutCodec, CodecItemTable};
use typedef_rs::{RuntimeItem, ToLiteral};

const TYPECAST_BINARY: &str = "typecast_binary";

pub struct Binary;

impl BinaryLayoutCodec for Binary {
    fn runtime_crate(&self) -> &'static str {
        TYPECAST_BINARY
    }

    fn supports_append(&self) -> bool {
        true
    }

    fn items(&self) -> CodecItemTable {
        CodecItemTable {
            codec: RuntimeItem::import(TYPECAST_BINARY, "", "Binary"),
            reader: RuntimeItem::import(TYPECAST_BINARY, "", "BinaryReader"),
            writer: RuntimeItem::import(TYPECAST_BINARY, "", "BinaryWriter"),
            error: RuntimeItem::path(TYPECAST_BINARY, "", "Error"),
            encode_failure: RuntimeItem::path(TYPECAST_BINARY, "", "EncodeFailure"),
            decode_failure: RuntimeItem::path(TYPECAST_BINARY, "", "DecodeFailure"),
        }
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::BYTE
    }

    fn generate_flag_units(&self, count: usize) -> TokenStream2 {
        let count = count.to_literal();

        quote!(let mut flags = [0; #count];)
    }

    fn generate_flag_mask(&self, mask: u16) -> TokenStream2 {
        let mask = u8::try_from(mask)
            .expect("binary flags are bytes")
            .to_literal();

        quote!(#mask)
    }

    fn generate_flags_write(&self) -> TokenStream2 {
        quote!(writer.write_raw(&flags);)
    }
}
