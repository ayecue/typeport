use super::{Field, Member, Span, TypeDeclaration, Variant};

/// An item a major's migration may pair with a previous-major item of another name.
pub trait Renamable {
    fn name(&self) -> &str;

    fn previous_name(&self) -> Option<&str>;

    fn span(&self) -> Span;

    fn resolve_previous_name(&self) -> &str {
        self.previous_name().unwrap_or_else(|| self.name())
    }
}

macro_rules! renamable {
    ($($item:ty),* $(,)?) => {
        $(
            impl Renamable for $item {
                fn name(&self) -> &str {
                    &self.name
                }

                fn previous_name(&self) -> Option<&str> {
                    self.previous_name.as_deref()
                }

                fn span(&self) -> Span {
                    self.span
                }
            }
        )*
    };
}

renamable!(TypeDeclaration, Field, Variant, Member);

impl<T: Renamable> Renamable for &T {
    fn name(&self) -> &str {
        (**self).name()
    }

    fn previous_name(&self) -> Option<&str> {
        (**self).previous_name()
    }

    fn span(&self) -> Span {
        (**self).span()
    }
}
