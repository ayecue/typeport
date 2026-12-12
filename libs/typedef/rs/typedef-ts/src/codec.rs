use oxc_ast::ast::{ClassElement, Statement};
use typedef_schema::{TypeDeclaration, Variant};

pub trait TsCodec<'a> {
    fn generate_struct_members(&self, declaration: &TypeDeclaration) -> Vec<ClassElement<'a>>;

    fn generate_union_members(&self, declaration: &TypeDeclaration) -> Vec<ClassElement<'a>>;

    fn generate_variant_members(
        &self,
        union: &TypeDeclaration,
        variant: &Variant,
    ) -> Vec<ClassElement<'a>>;

    fn generate_enumeration_functions(&self, declaration: &TypeDeclaration) -> Vec<Statement<'a>>;
}
