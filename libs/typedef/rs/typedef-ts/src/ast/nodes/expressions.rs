use oxc_ast::ast::{
    Argument, ArrayExpressionElement, ArrowFunctionBody, AssignmentOperator, AssignmentTarget,
    BigintBase, BinaryOperator, BindingPattern, Expression, FormalParameter, FormalParameterKind,
    FormalParameters, IdentifierName, LogicalOperator, NumberBase, ObjectPropertyKind, PropertyKey,
    PropertyKind, SimpleAssignmentTarget, TSType, TemplateElement, TemplateElementValue,
    UpdateOperator,
};
use oxc_span::SPAN;

use super::Ts;

const CONST: &str = "const";
const THIS: &str = "this";
const UNDEFINED: &str = "undefined";
const PATH_SEPARATOR: char = '.';

impl<'a> Ts<'a> {
    pub fn create_id(&self, name: &str) -> Expression<'a> {
        Expression::new_identifier(SPAN, self.allocate_text(name), self)
    }

    pub fn create_this(&self) -> Expression<'a> {
        Expression::new_this_expression(SPAN, self)
    }

    pub fn create_super(&self) -> Expression<'a> {
        Expression::new_super(SPAN, self)
    }

    pub fn create_number_literal(&self, value: impl Into<f64>) -> Expression<'a> {
        let value = value.into();

        // The printer emits infinite numeric literals as references to the global Infinity.
        if value.is_infinite() && self.is_reserved("Infinity") {
            return self.create_member(
                self.create_global("Number"),
                if value.is_sign_positive() {
                    "POSITIVE_INFINITY"
                } else {
                    "NEGATIVE_INFINITY"
                },
            );
        }

        Expression::new_numeric_literal(SPAN, value, None, NumberBase::Decimal, self)
    }

    pub fn create_bigint_literal(&self, value: i128) -> Expression<'a> {
        Expression::new_big_int_literal(
            SPAN,
            self.allocate_text(&value.to_string()),
            None,
            BigintBase::Decimal,
            self,
        )
    }

    pub fn create_string_literal(&self, value: &str) -> Expression<'a> {
        Expression::new_string_literal(SPAN, self.allocate_text(value), None, self)
    }

    pub fn create_boolean_literal(&self, value: bool) -> Expression<'a> {
        Expression::new_boolean_literal(SPAN, value, self)
    }

    pub fn create_null_literal(&self) -> Expression<'a> {
        Expression::new_null_literal(SPAN, self)
    }

    pub fn create_undefined_literal(&self) -> Expression<'a> {
        self.create_id(UNDEFINED)
    }

    pub fn create_arrow(&self, parameter: &str, body: Expression<'a>) -> Expression<'a> {
        let parameter = FormalParameter::new(
            SPAN,
            self.allocate_vec([]),
            BindingPattern::new_binding_identifier(SPAN, self.allocate_text(parameter), self),
            None,
            None,
            false,
            None,
            false,
            false,
            self,
        );
        let parameters = FormalParameters::boxed(
            SPAN,
            FormalParameterKind::ArrowFormalParameters,
            self.allocate_vec([parameter]),
            None,
            self,
        );

        Expression::new_arrow_function_expression(
            SPAN,
            false,
            None,
            parameters,
            None,
            ArrowFunctionBody::from(body),
            self,
        )
    }

    pub fn create_thunk(&self, body: Expression<'a>) -> Expression<'a> {
        let parameters = FormalParameters::boxed(
            SPAN,
            FormalParameterKind::ArrowFormalParameters,
            self.allocate_vec([]),
            None,
            self,
        );

        Expression::new_arrow_function_expression(
            SPAN,
            false,
            None,
            parameters,
            None,
            ArrowFunctionBody::from(body),
            self,
        )
    }

    pub fn create_member(&self, object: Expression<'a>, property: &str) -> Expression<'a> {
        Expression::new_static_member_expression(
            SPAN,
            object,
            IdentifierName::new(SPAN, self.allocate_text(property), self),
            false,
            self,
        )
    }

    pub fn create_index(&self, object: Expression<'a>, index: Expression<'a>) -> Expression<'a> {
        Expression::new_computed_member_expression(SPAN, object, index, false, self)
    }

    pub fn create_non_null(&self, expression: Expression<'a>) -> Expression<'a> {
        Expression::new_ts_non_null_expression(SPAN, expression, self)
    }

    pub fn create_path(&self, path: &str) -> Expression<'a> {
        let mut segments = path.split(PATH_SEPARATOR);
        let first = match segments.next() {
            Some(THIS) => self.create_this(),
            first => self.create_id(first.unwrap_or(path)),
        };

        segments.fold(first, |object, segment| self.create_member(object, segment))
    }

    pub fn create_call(
        &self,
        callee: Expression<'a>,
        arguments: Vec<Expression<'a>>,
    ) -> Expression<'a> {
        Expression::new_call_expression(
            SPAN,
            callee,
            None,
            self.allocate_arguments(arguments),
            false,
            self,
        )
    }

    pub fn create_method_call(
        &self,
        object: Expression<'a>,
        method: &str,
        arguments: Vec<Expression<'a>>,
    ) -> Expression<'a> {
        let callee = self.create_member(object, method);

        self.create_call(callee, arguments)
    }

    pub fn create_new(
        &self,
        class: Expression<'a>,
        arguments: Vec<Expression<'a>>,
    ) -> Expression<'a> {
        Expression::new_new_expression(SPAN, class, None, self.allocate_arguments(arguments), self)
    }

    pub fn create_generic_new(
        &self,
        class: Expression<'a>,
        types: Vec<TSType<'a>>,
        arguments: Vec<Expression<'a>>,
    ) -> Expression<'a> {
        Expression::new_new_expression(
            SPAN,
            class,
            self.create_type_arguments(types),
            self.allocate_arguments(arguments),
            self,
        )
    }

    fn allocate_arguments(
        &self,
        arguments: Vec<Expression<'a>>,
    ) -> oxc_allocator::ArenaVec<'a, Argument<'a>> {
        self.allocate_vec(arguments.into_iter().map(Argument::from))
    }

    pub fn create_binary(
        &self,
        left: Expression<'a>,
        operator: BinaryOperator,
        right: Expression<'a>,
    ) -> Expression<'a> {
        Expression::new_binary_expression(SPAN, left, operator, right, self)
    }

    pub fn create_and(&self, left: Expression<'a>, right: Expression<'a>) -> Expression<'a> {
        Expression::new_logical_expression(SPAN, left, LogicalOperator::And, right, self)
    }

    pub fn create_or(&self, left: Expression<'a>, right: Expression<'a>) -> Expression<'a> {
        Expression::new_logical_expression(SPAN, left, LogicalOperator::Or, right, self)
    }

    pub fn create_coalesce(&self, left: Expression<'a>, right: Expression<'a>) -> Expression<'a> {
        Expression::new_logical_expression(SPAN, left, LogicalOperator::Coalesce, right, self)
    }

    pub fn create_conditional(
        &self,
        test: Expression<'a>,
        consequent: Expression<'a>,
        alternate: Expression<'a>,
    ) -> Expression<'a> {
        Expression::new_conditional_expression(SPAN, test, consequent, alternate, self)
    }

    pub fn wrap_in_parentheses(&self, expression: Expression<'a>) -> Expression<'a> {
        Expression::new_parenthesized_expression(SPAN, expression, self)
    }

    pub fn create_assignment(
        &self,
        target: Expression<'a>,
        value: Expression<'a>,
    ) -> Expression<'a> {
        let target = match target {
            Expression::Identifier(identifier) => {
                AssignmentTarget::new_assignment_target_identifier(SPAN, identifier.name, self)
            }
            Expression::StaticMemberExpression(member) => {
                let member = member.unbox();

                AssignmentTarget::new_static_member_expression(
                    SPAN,
                    member.object,
                    member.property,
                    false,
                    self,
                )
            }
            Expression::ComputedMemberExpression(member) => {
                let member = member.unbox();

                AssignmentTarget::new_computed_member_expression(
                    SPAN,
                    member.object,
                    member.expression,
                    false,
                    self,
                )
            }
            _ => unreachable!("assignments are to names or properties"),
        };

        Expression::new_assignment_expression(SPAN, AssignmentOperator::Assign, target, value, self)
    }

    pub fn create_decrement(&self, name: &str) -> Expression<'a> {
        Expression::new_update_expression(
            SPAN,
            UpdateOperator::Decrement,
            false,
            SimpleAssignmentTarget::new_assignment_target_identifier(
                SPAN,
                self.allocate_text(name),
                self,
            ),
            self,
        )
    }

    pub fn create_as(&self, expression: Expression<'a>, ty: TSType<'a>) -> Expression<'a> {
        Expression::new_ts_as_expression(SPAN, expression, ty, self)
    }

    pub fn create_as_const(&self, expression: Expression<'a>) -> Expression<'a> {
        let ty = self.create_type(CONST, Vec::new());

        self.create_as(expression, ty)
    }

    pub fn create_object(&self, properties: Vec<(&str, Expression<'a>)>) -> Expression<'a> {
        let properties = properties.into_iter().map(|(key, value)| {
            let shorthand =
                matches!(&value, Expression::Identifier(identifier) if identifier.name == key);

            ObjectPropertyKind::new_object_property(
                SPAN,
                PropertyKind::Init,
                PropertyKey::new_static_identifier(SPAN, self.allocate_text(key), self),
                value,
                false,
                shorthand,
                false,
                self,
            )
        });

        Expression::new_object_expression(SPAN, self.allocate_vec(properties), self)
    }

    pub fn create_text_keyed_object(
        &self,
        properties: Vec<(&str, Expression<'a>)>,
    ) -> Expression<'a> {
        let properties = properties.into_iter().map(|(key, value)| {
            ObjectPropertyKind::new_object_property(
                SPAN,
                PropertyKind::Init,
                PropertyKey::from(self.create_string_literal(key)),
                value,
                false,
                false,
                false,
                self,
            )
        });

        Expression::new_object_expression(SPAN, self.allocate_vec(properties), self)
    }

    pub fn create_object_with_spread(
        &self,
        base: Expression<'a>,
        properties: Vec<(&str, Expression<'a>)>,
    ) -> Expression<'a> {
        let Expression::ObjectExpression(mut object) = self.create_object(properties) else {
            unreachable!("an object");
        };

        object
            .properties
            .insert(0, ObjectPropertyKind::new_spread_property(SPAN, base, self));

        Expression::ObjectExpression(object)
    }

    pub fn create_object_spread(&self, objects: Vec<Expression<'a>>) -> Expression<'a> {
        let properties = objects
            .into_iter()
            .map(|object| ObjectPropertyKind::new_spread_property(SPAN, object, self));

        Expression::new_object_expression(SPAN, self.allocate_vec(properties), self)
    }

    pub fn create_array_spread(&self, iterables: Vec<Expression<'a>>) -> Expression<'a> {
        let items = iterables
            .into_iter()
            .map(|iterable| ArrayExpressionElement::new_spread_element(SPAN, iterable, self));

        Expression::new_array_expression(SPAN, self.allocate_vec(items), self)
    }

    pub fn create_array_literal(&self, items: Vec<Expression<'a>>) -> Expression<'a> {
        Expression::new_array_expression(
            SPAN,
            self.allocate_vec(items.into_iter().map(ArrayExpressionElement::from)),
            self,
        )
    }

    pub fn create_template(
        &self,
        texts: &[&str],
        expressions: Vec<Expression<'a>>,
    ) -> Expression<'a> {
        let last = texts.len().saturating_sub(1);
        let quasis = texts.iter().enumerate().map(|(index, text)| {
            let raw = text
                .replace('\\', "\\\\")
                .replace('`', "\\`")
                .replace("${", "\\${");

            TemplateElement::new(
                SPAN,
                TemplateElementValue {
                    raw: self.allocate_text(&raw).into(),
                    cooked: Some(self.allocate_text(text).into()),
                },
                index == last,
                self,
            )
        });

        Expression::new_template_literal(
            SPAN,
            self.allocate_vec(quasis),
            self.allocate_vec(expressions),
            self,
        )
    }
}
