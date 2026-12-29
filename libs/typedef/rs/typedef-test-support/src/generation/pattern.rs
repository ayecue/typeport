use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use typedef_schema::PatternTable;

pub struct EncodedPattern;

impl EncodedPattern {
    pub const SCHEMA: &str = r#"
        struct S {
            accent: string(4..=6, match "é{2,3}"),
            prefix: string(match "日本|日本語"),
            glyph: string(match "🦀|[α-ω]"),
            escaped: string(match "\\x{e9}\\u{65e5}"),
            repeated: string(2..=6, match "é{2,3}"),
            digits: string(match "\\d+"),
            ascii: string(match "(?-u)\\d+"),
            words: string(match "\\w+"),
            whitespace: string(match "\\s+"),
            controls: string(match "\\p{Cc}+"),
            sequence: string(match "\\x00\\t\\n\\r\\x1b")
        }
    "#;

    pub fn assert_tables(patterns: &[&str], payloads: &[String]) {
        assert_eq!(
            patterns,
            [
                "é{2,3}",
                "日本|日本語",
                "🦀|[α-ω]",
                r"\x{e9}\u{65e5}",
                r"\d+",
                r"(?-u)\d+",
                r"\w+",
                r"\s+",
                r"\p{Cc}+",
                r"\x00\t\n\r\x1b"
            ]
        );
        assert_eq!(payloads.len(), patterns.len());

        for (source, payload) in patterns.iter().zip(payloads) {
            let table = PatternTable::compile(source).expect("the pattern compiles");

            Self::assert_decodes_to_table(payload, &table);
        }
    }

    pub fn assert_decodes_to_table(base64: &str, table: &PatternTable) {
        let bytes = STANDARD.decode(base64).expect("canonical padded base64");
        let mut cursor = Cursor::new(&bytes);

        assert_eq!(cursor.take_u16(), table.start, "start state");

        let base_len = cursor.take_u32();
        let next_len = cursor.take_u32();

        assert_eq!(usize::try_from(base_len).expect("fits"), table.base.len());
        assert_eq!(usize::try_from(next_len).expect("fits"), table.next.len());

        let classes = cursor.take(table.classes.len());

        assert_eq!(classes, &table.classes[..], "byte classes");

        let base: Vec<u32> = (0..table.base.len()).map(|_| cursor.take_u32()).collect();

        assert_eq!(base, table.base, "base transitions");

        let next: Vec<u16> = (0..table.next.len()).map(|_| cursor.take_u16()).collect();

        assert_eq!(next, table.next, "next transitions");

        assert_eq!(table.owner.len(), table.next.len());

        let owner: Vec<u16> = (0..table.next.len()).map(|_| cursor.take_u16()).collect();

        assert_eq!(owner, table.owner, "owner states");

        let acceptance: Vec<bool> = cursor
            .take(table.acceptance.len())
            .iter()
            .map(|byte| match byte {
                0 => false,
                1 => true,
                other => panic!("non-boolean acceptance flag {other}"),
            })
            .collect();

        assert_eq!(acceptance, table.acceptance, "acceptance flags");
        assert_eq!(cursor.bytes_left(), 0, "no trailing bytes in table payload");
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, count: usize) -> &'a [u8] {
        let slice = self
            .bytes
            .get(self.offset..self.offset + count)
            .expect("the field fits in the buffer");

        self.offset += count;

        slice
    }

    fn take_u16(&mut self) -> u16 {
        let bytes: [u8; 2] = self.take(2).try_into().expect("two bytes");

        u16::from_le_bytes(bytes)
    }

    fn take_u32(&mut self) -> u32 {
        let bytes: [u8; 4] = self.take(4).try_into().expect("four bytes");

        u32::from_le_bytes(bytes)
    }

    fn bytes_left(&self) -> usize {
        self.bytes.len() - self.offset
    }
}
