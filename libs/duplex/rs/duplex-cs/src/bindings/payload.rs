use typecast_binary_cs::Binary;
use typecast_binary_layout_cs::{BinaryLayoutCodec, BinaryStatementBuilder};
use typedef_cs::{CsCode, CsText, CsType};
use typedef_schema::{TypeRef, TypeShape};

use super::DUPLEX;

pub(super) struct Payload;

impl Payload {
    pub(super) fn format_type(shape: Option<&TypeShape<'_>>) -> String {
        shape.map_or_else(|| format!("{DUPLEX}.Unit"), CsType::to_cs_type)
    }

    pub(super) fn write_codec(
        code: &mut CsCode,
        codec: &BinaryStatementBuilder<'_, '_>,
        owner: &str,
        segment: &str,
        shape: &TypeShape<'_>,
        ty: &TypeRef,
    ) {
        let name = format!("{owner}.{segment}").to_string_literal();
        let value = shape.to_cs_type();
        let descriptor = format!("{DUPLEX}.PayloadType<{value}>");

        code.write_line(format!(
            "public static readonly {descriptor} {segment}Payload = new {descriptor}({name});"
        ));
        code.write_line(format!("public static readonly {DUPLEX}.PayloadOperations<{value}> {segment}Operations = new {DUPLEX}.PayloadOperations<{value}>({segment}Payload, Write{segment}, Read{segment});"));
        code.write_line("");
        code.write_block(
            format!(
                "private static void Write{segment}({}, {value} value)",
                Binary.writer_parameter()
            ),
            |code| {
                codec.reset_locals();
                codec.write_at_import_minor(code, "writer", ty, |code| {
                    codec.write_unspecialized_value(code, shape, "value");
                });
            },
        );
        code.write_line("");
        code.write_block(
            format!(
                "private static {value} Read{segment}({})",
                Binary.reader_parameter()
            ),
            |code| {
                codec.reset_locals();
                codec.write_at_import_minor(code, "reader", ty, |code| {
                    codec.read_unspecialized_value(code, shape, "value");
                });
                code.write_line("return value;");
            },
        );
        code.write_line("");
    }
}
