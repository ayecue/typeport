use oxc_ast::ast::{
    BinaryOperator, BindingPattern, Expression, ForStatementInit, ForStatementLeft, Statement,
    SwitchCase, TSType, VariableDeclarationKind, VariableDeclarator,
};
use oxc_span::SPAN;

use super::Ts;

impl<'a> Ts<'a> {
    pub fn create_expression_statement(&self, expression: Expression<'a>) -> Statement<'a> {
        Statement::new_expression_statement(SPAN, expression, self)
    }

    pub fn create_return(&self, value: Option<Expression<'a>>) -> Statement<'a> {
        Statement::new_return_statement(SPAN, value, self)
    }

    pub fn create_throw(&self, error: Expression<'a>) -> Statement<'a> {
        Statement::new_throw_statement(SPAN, error, self)
    }

    pub fn create_block(&self, body: Vec<Statement<'a>>) -> Statement<'a> {
        Statement::new_block_statement(SPAN, self.allocate_vec(body), self)
    }

    fn create_declarator(
        &self,
        name: &str,
        ty: Option<TSType<'a>>,
        init: Option<Expression<'a>>,
    ) -> VariableDeclarator<'a> {
        VariableDeclarator::new(
            SPAN,
            BindingPattern::new_binding_identifier(SPAN, self.allocate_text(name), self),
            ty.map(|ty| self.create_annotation(ty)),
            init,
            false,
            self,
        )
    }

    pub fn create_const(
        &self,
        name: &str,
        ty: Option<TSType<'a>>,
        value: Expression<'a>,
    ) -> Statement<'a> {
        self.create_variable(VariableDeclarationKind::Const, name, ty, Some(value))
    }

    pub fn create_let(&self, name: &str, ty: TSType<'a>, value: Expression<'a>) -> Statement<'a> {
        self.create_variable(VariableDeclarationKind::Let, name, Some(ty), Some(value))
    }

    fn create_variable(
        &self,
        kind: VariableDeclarationKind,
        name: &str,
        ty: Option<TSType<'a>>,
        value: Option<Expression<'a>>,
    ) -> Statement<'a> {
        Statement::new_variable_declaration(
            SPAN,
            kind,
            self.allocate_vec([self.create_declarator(name, ty, value)]),
            false,
            self,
        )
    }

    pub fn create_if(
        &self,
        test: Expression<'a>,
        consequent: Vec<Statement<'a>>,
        alternate: Option<Vec<Statement<'a>>>,
    ) -> Statement<'a> {
        Statement::new_if_statement(
            SPAN,
            test,
            self.create_block(consequent),
            alternate.map(|alternate| self.create_block(alternate)),
            self,
        )
    }

    pub fn create_for_of(
        &self,
        item: &str,
        items: Expression<'a>,
        body: Vec<Statement<'a>>,
    ) -> Statement<'a> {
        let left = ForStatementLeft::new_variable_declaration(
            SPAN,
            VariableDeclarationKind::Const,
            self.allocate_vec([self.create_declarator(item, None, None)]),
            false,
            self,
        );

        Statement::new_for_of_statement(SPAN, false, left, items, self.create_block(body), self)
    }

    pub fn create_repeat(
        &self,
        count: &str,
        start: Expression<'a>,
        body: Vec<Statement<'a>>,
    ) -> Statement<'a> {
        let init = ForStatementInit::new_variable_declaration(
            SPAN,
            VariableDeclarationKind::Let,
            self.allocate_vec([self.create_declarator(count, None, Some(start))]),
            false,
            self,
        );
        let test = self.create_binary(
            self.create_id(count),
            BinaryOperator::GreaterThan,
            self.create_number_literal(0),
        );

        Statement::new_for_statement(
            SPAN,
            Some(init),
            Some(test),
            Some(self.create_decrement(count)),
            self.create_block(body),
            self,
        )
    }

    pub fn create_switch(
        &self,
        value: Expression<'a>,
        cases: Vec<(Expression<'a>, Vec<Statement<'a>>)>,
        default: Vec<Statement<'a>>,
    ) -> Statement<'a> {
        let cases = cases
            .into_iter()
            .map(|(test, body)| SwitchCase::new(SPAN, Some(test), self.allocate_vec(body), self))
            .chain([SwitchCase::new(
                SPAN,
                None,
                self.allocate_vec(default),
                self,
            )]);

        Statement::new_switch_statement(SPAN, value, self.allocate_vec(cases), self)
    }
}
