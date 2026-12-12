use typedef_schema::{TypeDeclaration, Variant};

use crate::syntax::code::CsCode;

pub trait CsCodec {
    fn write_struct_members(&self, code: &mut CsCode, declaration: &TypeDeclaration);

    fn write_union_members(&self, code: &mut CsCode, declaration: &TypeDeclaration);

    fn write_variant_members(&self, code: &mut CsCode, union: &TypeDeclaration, variant: &Variant);

    fn write_enumeration_members(&self, code: &mut CsCode, declaration: &TypeDeclaration);
}
