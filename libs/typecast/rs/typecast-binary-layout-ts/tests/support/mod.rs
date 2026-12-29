use oxc_ast::ast::ClassElement;
use typecast_binary_layout::{BinaryLayout, FieldsPlan, FlagWidth, TypeContent};
use typecast_binary_layout_ts::BinaryLayoutCodec;
use typedef_ts::Ts;

pub struct ByteCodec;

impl BinaryLayoutCodec for ByteCodec {
    fn runtime_package(&self) -> &'static str {
        "@test/custom-binary"
    }

    fn reader_type(&self) -> &'static str {
        "CustomReader"
    }

    fn writer_type(&self) -> &'static str {
        "CustomWriter"
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::BYTE
    }

    fn flags_write_method(&self) -> &'static str {
        "writeFlagsUnit"
    }

    fn presence_write_method(&self) -> &'static str {
        "writePresenceFlag"
    }
}

pub struct WideCodec;

impl BinaryLayoutCodec for WideCodec {
    fn runtime_package(&self) -> &'static str {
        "@test/wide"
    }

    fn reader_type(&self) -> &'static str {
        "WideReader"
    }

    fn writer_type(&self) -> &'static str {
        "WideWriter"
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::new(16)
    }

    fn flags_write_method(&self) -> &'static str {
        "writeWideFlags"
    }

    fn presence_write_method(&self) -> &'static str {
        "writeWidePresence"
    }
}

pub struct Support;

impl Support {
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

    pub fn render_members<'a>(
        ts: &Ts<'a>,
        class_name: &str,
        members: Vec<ClassElement<'a>>,
    ) -> String {
        let class = ts.create_class(oxc_span::SPAN, class_name, false, None, members);

        ts.print(vec![class])
    }

    pub fn render_expression<'a>(ts: &Ts<'a>, expression: oxc_ast::ast::Expression<'a>) -> String {
        let statement = ts.create_const("result", None, expression);
        let text = ts.print(vec![statement]);

        text.trim()
            .strip_prefix("const result = ")
            .and_then(|suffix| suffix.strip_suffix(';'))
            .unwrap_or_else(|| panic!("an initializer in {text:?}"))
            .to_owned()
    }
}

pub static ADDITIONS: typedef_schema::AdditionTable = typedef_schema::AdditionTable::EMPTY;
