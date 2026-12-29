use oxc_allocator::ArenaBox;
use oxc_ast::ast::{
    IdentifierName, TSType, TSTypeAnnotation, TSTypeName, TSTypeParameterInstantiation,
    TSTypeQueryExprName,
};
use oxc_span::SPAN;

use super::Ts;

const PATH_SEPARATOR: char = '.';

impl<'a> Ts<'a> {
    pub fn create_type(&self, path: &str, arguments: Vec<TSType<'a>>) -> TSType<'a> {
        TSType::new_ts_type_reference(
            SPAN,
            self.create_type_name(path),
            self.create_type_arguments(arguments),
            self,
        )
    }

    pub fn create_typeof(&self, path: &str) -> TSType<'a> {
        let mut segments = path.rsplitn(2, PATH_SEPARATOR);
        let last = segments.next().unwrap_or(path);
        let name = match segments.next() {
            Some(left) => TSTypeQueryExprName::new_qualified_name(
                SPAN,
                self.create_type_name(left),
                IdentifierName::new(SPAN, self.allocate_text(last), self),
                self,
            ),
            None => {
                TSTypeQueryExprName::new_identifier_reference(SPAN, self.allocate_text(path), self)
            }
        };

        TSType::new_ts_type_query(SPAN, name, None, self)
    }

    pub(super) fn create_type_name(&self, path: &str) -> TSTypeName<'a> {
        let mut segments = path.split(PATH_SEPARATOR);
        let first = segments.next().unwrap_or(path);
        let mut name = TSTypeName::new_identifier_reference(SPAN, self.allocate_text(first), self);

        for segment in segments {
            name = TSTypeName::new_qualified_name(
                SPAN,
                name,
                IdentifierName::new(SPAN, self.allocate_text(segment), self),
                self,
            );
        }

        name
    }

    pub fn create_type_arguments(
        &self,
        arguments: Vec<TSType<'a>>,
    ) -> Option<ArenaBox<'a, TSTypeParameterInstantiation<'a>>> {
        (!arguments.is_empty())
            .then(|| TSTypeParameterInstantiation::boxed(SPAN, self.allocate_vec(arguments), self))
    }

    pub fn create_boolean_type(&self) -> TSType<'a> {
        TSType::new_ts_boolean_keyword(SPAN, self)
    }

    pub fn create_number_type(&self) -> TSType<'a> {
        TSType::new_ts_number_keyword(SPAN, self)
    }

    pub fn create_bigint_type(&self) -> TSType<'a> {
        TSType::new_ts_big_int_keyword(SPAN, self)
    }

    pub fn create_string_type(&self) -> TSType<'a> {
        TSType::new_ts_string_keyword(SPAN, self)
    }

    pub fn create_void_type(&self) -> TSType<'a> {
        TSType::new_ts_void_keyword(SPAN, self)
    }

    pub fn create_unknown_type(&self) -> TSType<'a> {
        TSType::new_ts_unknown_keyword(SPAN, self)
    }

    pub fn create_null_type(&self) -> TSType<'a> {
        TSType::new_ts_null_keyword(SPAN, self)
    }

    pub fn create_undefined_type(&self) -> TSType<'a> {
        TSType::new_ts_undefined_keyword(SPAN, self)
    }

    pub fn create_array_type(&self, item: TSType<'a>) -> TSType<'a> {
        TSType::new_ts_array_type(SPAN, item, self)
    }

    pub fn create_union_type(&self, types: Vec<TSType<'a>>) -> TSType<'a> {
        TSType::new_ts_union_type(SPAN, self.allocate_vec(types), self)
    }

    pub fn create_annotation(&self, ty: TSType<'a>) -> ArenaBox<'a, TSTypeAnnotation<'a>> {
        TSTypeAnnotation::boxed(SPAN, ty, self)
    }
}
