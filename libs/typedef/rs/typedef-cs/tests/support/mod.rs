use typedef_cs::{CsCode, CsCodec, CsDeclarationBuilder};
use typedef_schema::{Schema, TypeDeclaration, Variant};

pub const SETTINGS: &str = r#"
enum Level {
    Warning,
    Error,
}

const MAX_CHARS: u32 = 160000;

struct Settings {
    name: string = "tool",
    max_chars: u32 = MAX_CHARS,
    level?: Level,
}

union Output {
    Text(string),
    File { path: string },
    Nothing,
}
"#;

pub struct MarkerCodec;

impl CsCodec for MarkerCodec {
    fn write_struct_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        code.write_line(format!("// codec of {}", declaration.name));
    }

    fn write_union_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        code.write_line(format!("// codec of {}", declaration.name));
    }

    fn write_variant_members(&self, code: &mut CsCode, _: &TypeDeclaration, variant: &Variant) {
        code.write_line(format!("// codec of {}", variant.name));
    }

    fn write_enumeration_members(&self, code: &mut CsCode, declaration: &TypeDeclaration) {
        code.write_line(format!("// codec of {}", declaration.name));
    }
}

pub fn declare(source: &str) -> String {
    let schema = Schema::parse(source).unwrap();
    let declarations = CsDeclarationBuilder::new(&schema).with_codec(&MarkerCodec);
    let mut code = CsCode::default();

    declarations.write_constants(&mut code);
    declarations.write_types(&mut code);

    code.into_text()
}

pub fn find_position(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("the generated code contains `{needle}`:\n{text}"))
}
