use typecast_binary_layout::{BinaryLayout, FieldsPlan, FlagWidth, TypeContent};
use typecast_binary_layout_cs::BinaryLayoutCodec;
use typedef_cs::CsCode;
use typedef_schema::{AdditionTable, TypeShape};

pub static ADDITIONS: AdditionTable = AdditionTable::EMPTY;

pub struct ByteCodec;

impl BinaryLayoutCodec for ByteCodec {
    fn error_path(&self) -> &'static str {
        "TestCompany.Codec.Errors"
    }

    fn reader_path(&self) -> &'static str {
        "TestCompany.Codec.BinaryReader"
    }

    fn writer_path(&self) -> &'static str {
        "TestCompany.Codec.BinaryWriter"
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::BYTE
    }

    fn format_flags_write(&self, flags: Option<&str>) -> String {
        match flags {
            Some(flags) => format!("writer.WriteFlagsRaw({flags});"),
            None => "writer.WriteFlagsRaw(0);".to_owned(),
        }
    }

    fn format_presence_write(&self, present: bool) -> String {
        format!("writer.WritePresenceFlag({});", u8::from(present))
    }
}

pub struct WideCodec;

impl BinaryLayoutCodec for WideCodec {
    fn error_path(&self) -> &'static str {
        "TestCompany.Wide.Errors"
    }

    fn reader_path(&self) -> &'static str {
        "TestCompany.Wide.Reader"
    }

    fn writer_path(&self) -> &'static str {
        "TestCompany.Wide.Writer"
    }

    fn flag_width(&self) -> FlagWidth {
        FlagWidth::new(16)
    }

    fn format_flags_write(&self, _flags: Option<&str>) -> String {
        "writer.WriteWideFlags();".to_owned()
    }

    fn format_presence_write(&self, present: bool) -> String {
        format!("writer.WriteWidePresence({present});")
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

    pub fn render_write_value(
        builder: &typecast_binary_layout_cs::BinaryStatementBuilder<'_, '_>,
        shape: &TypeShape<'_>,
        value: &str,
    ) -> String {
        let mut code = CsCode::default();

        builder.write_value(&mut code, shape, value);

        code.into_text()
    }

    pub fn render_read_value(
        builder: &typecast_binary_layout_cs::BinaryStatementBuilder<'_, '_>,
        shape: &TypeShape<'_>,
        target: &str,
    ) -> String {
        let mut code = CsCode::default();

        builder.read_value(&mut code, shape, target);

        code.into_text()
    }
}
