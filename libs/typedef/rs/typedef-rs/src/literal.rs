use proc_macro2::Literal;

/// A number as a literal of the type Rust infers at its position.
pub trait ToLiteral {
    fn to_literal(self) -> Literal;
}

impl ToLiteral for u8 {
    fn to_literal(self) -> Literal {
        Literal::u8_unsuffixed(self)
    }
}

impl ToLiteral for u16 {
    fn to_literal(self) -> Literal {
        Literal::u16_unsuffixed(self)
    }
}

impl ToLiteral for u32 {
    fn to_literal(self) -> Literal {
        Literal::u32_unsuffixed(self)
    }
}

impl ToLiteral for u64 {
    fn to_literal(self) -> Literal {
        Literal::u64_unsuffixed(self)
    }
}

impl ToLiteral for usize {
    fn to_literal(self) -> Literal {
        Literal::usize_unsuffixed(self)
    }
}

impl ToLiteral for i128 {
    fn to_literal(self) -> Literal {
        Literal::i128_unsuffixed(self)
    }
}

impl ToLiteral for f32 {
    fn to_literal(self) -> Literal {
        Literal::f32_unsuffixed(self)
    }
}

impl ToLiteral for f64 {
    fn to_literal(self) -> Literal {
        Literal::f64_unsuffixed(self)
    }
}
