use super::Ts;

/// Generators record each emitted symbol so module imports contain only used names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeSymbol {
    pub package: &'static str,
    pub name: &'static str,
    pub type_only: bool,
}

impl RuntimeSymbol {
    #[must_use]
    pub const fn new_value(package: &'static str, name: &'static str) -> Self {
        Self {
            package,
            name,
            type_only: false,
        }
    }

    #[must_use]
    pub const fn new_type_only(package: &'static str, name: &'static str) -> Self {
        Self {
            package,
            name,
            type_only: true,
        }
    }
}

impl Ts<'_> {
    pub fn import_runtime(&self, symbol: RuntimeSymbol) -> &'static str {
        let mut symbols = self.runtime_symbols.borrow_mut();

        if !symbols.contains(&symbol) {
            symbols.push(symbol);
        }

        symbol.name
    }

    /// The runtime symbols the module uses, in the order of their first use.
    pub fn list_runtime_symbols(&self) -> Vec<RuntimeSymbol> {
        self.runtime_symbols.borrow().clone()
    }
}
