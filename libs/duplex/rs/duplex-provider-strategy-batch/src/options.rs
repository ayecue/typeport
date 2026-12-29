use duplex_strategy::{Bundle, SendContext, Urgency};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Options {
    pub bundle: Bundle,
    pub urgency: Urgency,
}

impl Options {
    pub fn resolve(context: &SendContext) -> Self {
        Self {
            bundle: context.bundle.unwrap_or(context.default_bundle),
            // There is no active writer to prompt before acceptance.
            urgency: if context.session.is_some() {
                context.urgency
            } else {
                Urgency::Ordinary
            },
        }
    }
}

#[cfg(test)]
#[path = "tests/options.rs"]
mod tests;
