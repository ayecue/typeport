use oxc_ast::ast::Statement;
use typedef_schema::TypeShape;

use super::BinaryStatementBuilder;

const ENTER: &str = "enter";
const ADVANCE: &str = "advance";
const EXIT: &str = "exit";
const INITIAL_POSITION: i32 = -1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Reader,
    Writer,
}

impl Side {
    pub(super) fn object(self) -> &'static str {
        match self {
            Self::Reader => super::READER,
            Self::Writer => super::WRITER,
        }
    }
}

impl<'a> BinaryStatementBuilder<'_, 'a> {
    pub fn requires(&self, shape: &TypeShape<'_>) -> bool {
        self.layout.requirements().requires(shape)
    }

    pub fn wrap_in_field(
        &self,
        side: Side,
        position: usize,
        shape: &TypeShape<'_>,
        statements: Vec<Statement<'a>>,
    ) -> Vec<Statement<'a>> {
        self.wrap_in_path(side, &[position], shape, statements)
    }

    pub fn wrap_in_path(
        &self,
        side: Side,
        path: &[usize],
        shape: &TypeShape<'_>,
        statements: Vec<Statement<'a>>,
    ) -> Vec<Statement<'a>> {
        if !self.requires(shape) {
            return statements;
        }

        let ts = self.ts;
        let object = side.object();
        let mut field_statements = Vec::with_capacity(statements.len() + path.len() * 2);

        for &position in path {
            field_statements.push(ts.create_expression_statement(ts.create_method_call(
                ts.create_id(object),
                ENTER,
                vec![ts.create_number_literal(f64::from(
                    u32::try_from(position).expect("a position fits 32 bits"),
                ))],
            )));
        }

        field_statements.extend(statements);
        for _ in path {
            field_statements.push(ts.create_expression_statement(ts.create_method_call(
                ts.create_id(object),
                EXIT,
                Vec::new(),
            )));
        }

        field_statements
    }

    pub fn create_item_loop(
        &self,
        side: Side,
        validates: bool,
        body: Vec<Statement<'a>>,
        repeat: impl FnOnce(Vec<Statement<'a>>) -> Statement<'a>,
    ) -> Vec<Statement<'a>> {
        if !validates {
            return vec![repeat(body)];
        }

        let ts = self.ts;
        let object = side.object();
        let mut item_statements = vec![ts.create_expression_statement(ts.create_method_call(
            ts.create_id(object),
            ADVANCE,
            Vec::new(),
        ))];

        item_statements.extend(body);

        vec![
            ts.create_expression_statement(ts.create_method_call(
                ts.create_id(object),
                ENTER,
                vec![ts.create_number_literal(INITIAL_POSITION)],
            )),
            repeat(item_statements),
            ts.create_expression_statement(ts.create_method_call(
                ts.create_id(object),
                EXIT,
                Vec::new(),
            )),
        ]
    }
}
