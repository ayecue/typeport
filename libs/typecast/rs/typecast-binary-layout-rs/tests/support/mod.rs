use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote};
use typecast_binary_layout::{BinaryLayout, FieldPlan, FieldsPlan, FlagWidth, TypeContent};
use typecast_binary_layout_rs::{BinaryLayoutCodec, CodecItemTable};
use typedef_rs::ToLiteral;
use typedef_schema::AdditionTable;
use typedef_test_support::RustSource;

pub static ADDITIONS: AdditionTable = AdditionTable::EMPTY;

pub struct TestCodec;

impl TestCodec {
    fn table(runtime: &'static str) -> CodecItemTable {
        use typedef_rs::RuntimeItem;

        CodecItemTable {
            codec: RuntimeItem::import(runtime, "", "Wire"),
            reader: RuntimeItem::import(runtime, "", "WireReader"),
            writer: RuntimeItem::import(runtime, "", "WireWriter"),
            error: RuntimeItem::path(runtime, "", "WireError"),
            encode_failure: RuntimeItem::path(runtime, "", "WireEncodeFailure"),
            decode_failure: RuntimeItem::path(runtime, "", "WireDecodeFailure"),
        }
    }
}

impl BinaryLayoutCodec for TestCodec {
    fn runtime_crate(&self) -> &'static str {
        "test_wire"
    }

    fn items(&self) -> CodecItemTable {
        Self::table(self.runtime_crate())
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::BYTE
    }

    fn generate_flag_units(&self, count: usize) -> TokenStream2 {
        let count = count.to_literal();

        quote!(let mut flags = [0u8; #count];)
    }

    fn generate_flag_mask(&self, mask: u16) -> TokenStream2 {
        let mask = u8::try_from(mask).expect("byte mask");

        mask.to_literal().into_token_stream()
    }

    fn generate_flags_write(&self) -> TokenStream2 {
        quote!(writer.write_flags(&flags);)
    }
}

pub struct AppendCodec;

impl BinaryLayoutCodec for AppendCodec {
    fn runtime_crate(&self) -> &'static str {
        "test_wire_append"
    }

    fn supports_append(&self) -> bool {
        true
    }

    fn items(&self) -> CodecItemTable {
        TestCodec::table(self.runtime_crate())
    }

    fn flag_width(&self) -> FlagWidth {
        TestCodec.flag_width()
    }

    fn generate_flag_units(&self, count: usize) -> TokenStream2 {
        TestCodec.generate_flag_units(count)
    }

    fn generate_flag_mask(&self, mask: u16) -> TokenStream2 {
        TestCodec.generate_flag_mask(mask)
    }

    fn generate_flags_write(&self) -> TokenStream2 {
        TestCodec.generate_flags_write()
    }
}

pub struct Support;

impl Support {
    pub fn assert_same_tokens(actual: &TokenStream2, reference: &TokenStream2) {
        assert_eq!(
            RustSource::compact(actual),
            RustSource::compact(reference),
            "actual {actual}, expected {reference}"
        );
    }

    pub fn field_plan<'s>(
        layout: &'s BinaryLayout<'s>,
        owner: &str,
        name: &str,
    ) -> &'s FieldPlan<'s> {
        Self::struct_fields(layout, owner)
            .fields()
            .find(|field| field.field.name == name)
            .unwrap_or_else(|| panic!("field {owner}.{name} is planned"))
    }

    pub fn struct_fields<'s>(layout: &'s BinaryLayout<'s>, name: &str) -> &'s FieldsPlan<'s> {
        match &layout
            .find_type(name)
            .unwrap_or_else(|| panic!("type {name} is planned"))
            .content
        {
            TypeContent::Struct(fields) => fields,
            content => panic!("a struct plan, got {content:?}"),
        }
    }

    pub fn path(source: &str) -> syn::Path {
        syn::parse_str(source).expect("a valid Rust path")
    }
}
