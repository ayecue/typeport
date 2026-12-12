use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use typedef_rs::runtime::STD_OK;
use typedef_rs::{RuntimeImportTable, ToLiteral};
use typedef_schema::{AdditionTable, ImportMinorTable, Schema, TypeRef};

use crate::runtime::TYPECAST_IMPORT_MINOR_MAPPING;

pub struct RustImportMinorBuilder<'s> {
    table: ImportMinorTable<'s>,
    runtime: &'s RuntimeImportTable,
}

impl<'s> RustImportMinorBuilder<'s> {
    #[must_use]
    pub fn new(
        schema: &'s Schema,
        additions: &AdditionTable,
        runtime: &'s RuntimeImportTable,
    ) -> Self {
        Self {
            table: ImportMinorTable::new(schema, additions),
            runtime,
        }
    }

    #[must_use]
    pub fn generate_write(&self, ty: &TypeRef, write: TokenStream2) -> TokenStream2 {
        let [typecast_import_minor_mapping, std_ok] =
            self.runtime.items([TYPECAST_IMPORT_MINOR_MAPPING, STD_OK]);

        match self.table.find(ty) {
            None => write,
            Some(minors) => {
                let minors = minors.iter().map(|minor| minor.to_literal());

                quote! {
                    writer.write_at_minor(#typecast_import_minor_mapping(&[#(#minors),*]).resolve(writer.minor()), |writer| {
                        #write
                        #std_ok(())
                    })?;
                }
            }
        }
    }

    #[must_use]
    pub fn generate_read(&self, ty: &TypeRef, read: TokenStream2) -> TokenStream2 {
        let [typecast_import_minor_mapping, std_ok] =
            self.runtime.items([TYPECAST_IMPORT_MINOR_MAPPING, STD_OK]);

        match self.table.find(ty) {
            None => read,
            Some(minors) => {
                let minors = minors.iter().map(|minor| minor.to_literal());

                quote! {
                    reader.read_at_minor(#typecast_import_minor_mapping(&[#(#minors),*]).resolve(reader.minor()), |reader| {
                        let value = #read;
                        #std_ok(value)
                    })?
                }
            }
        }
    }
}
