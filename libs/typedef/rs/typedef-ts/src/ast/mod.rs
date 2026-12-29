mod comments;
mod names;
mod nodes;
mod runtime;

use std::cell::RefCell;
use std::collections::HashSet;

use comments::CommentStorage;
pub use nodes::{
    ClassMemberModifiers, EnumMember, Import, InterfaceProperty, Parameter, TypeParameter,
};
use oxc_allocator::{Allocator, ArenaVec, GetAllocator};
use oxc_ast::ast::{Program, Statement};
use oxc_ast::builder::{AstBuilder, GetAstBuilder};
use oxc_codegen::{Codegen, CodegenOptions, IndentChar};
use oxc_span::{SPAN, SourceType, Span};
pub use runtime::RuntimeSymbol;
use typedef_schema::DocumentationRef;

const INDENT_WIDTH: usize = 2;

pub struct Ts<'a> {
    builder: AstBuilder<'a>,
    comments: RefCell<CommentStorage>,
    names: RefCell<HashSet<String>>,
    runtime_symbols: RefCell<Vec<(RuntimeSymbol, &'a str)>>,
    alias_bindings: RefCell<Vec<(String, &'a str)>>,
    alias_prefix: &'static str,
}

impl<'a> GetAstBuilder<'a> for Ts<'a> {
    type Builder = AstBuilder<'a>;

    fn builder(&self) -> &AstBuilder<'a> {
        &self.builder
    }
}

impl<'a> GetAllocator<'a> for Ts<'a> {
    fn allocator(&self) -> &'a Allocator {
        self.builder.allocator()
    }
}

impl<'a> Ts<'a> {
    pub fn new(allocator: &'a Allocator) -> Self {
        Self {
            builder: AstBuilder::new(allocator),
            comments: RefCell::default(),
            names: RefCell::default(),
            runtime_symbols: RefCell::default(),
            alias_bindings: RefCell::default(),
            alias_prefix: "Typeport",
        }
    }

    #[must_use]
    pub fn with_alias_prefix(mut self, prefix: &'static str) -> Self {
        self.alias_prefix = prefix;

        self
    }

    pub fn allocate_text(&self, text: &str) -> &'a str {
        self.allocator().alloc_str(text)
    }

    pub fn allocate_vec<T>(&self, items: impl IntoIterator<Item = T>) -> ArenaVec<'a, T> {
        ArenaVec::from_iter_in(items, self)
    }

    pub fn attach_docs(&self, docs: &DocumentationRef) -> Span {
        self.comments.borrow_mut().add_documentation(docs.lines())
    }

    pub fn attach_doc(&self, line: String) -> Span {
        self.comments.borrow_mut().add_documentation(&[line])
    }

    pub fn add_header(&self, line: &str) {
        self.comments.borrow_mut().add_header(line);
    }

    pub fn print(&self, body: Vec<Statement<'a>>) -> String {
        let (text, comments) = self.comments.take().into_parts();
        let program = Program::new(
            SPAN,
            SourceType::ts(),
            self.allocate_text(&text),
            self.allocate_vec(comments),
            None,
            self.allocate_vec([]),
            self.allocate_vec(body),
            self,
        );

        Codegen::new()
            .with_options(CodegenOptions {
                indent_char: IndentChar::Space,
                indent_width: INDENT_WIDTH,
                ..CodegenOptions::default()
            })
            .build(&program)
            .code
    }
}
