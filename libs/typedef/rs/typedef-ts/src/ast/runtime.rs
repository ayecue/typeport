use super::{Import, Ts};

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

impl<'a> Ts<'a> {
    pub fn import_runtime(&self, symbol: RuntimeSymbol) -> &'a str {
        let mut symbols = self.runtime_symbols.borrow_mut();

        if let Some((entry, local)) = symbols.iter_mut().find(|(candidate, _)| {
            candidate.package == symbol.package && candidate.name == symbol.name
        }) {
            entry.type_only &= symbol.type_only;

            return local;
        }

        let local = self.allocate_text(&self.allocate_name(symbol.name));

        symbols.push((symbol, local));

        local
    }

    pub fn create_runtime_import(&self, symbol: RuntimeSymbol) -> Import {
        let local = self.import_runtime(symbol);

        Import {
            name: symbol.name.to_owned(),
            alias: (local != symbol.name).then(|| local.to_owned()),
            type_only: symbol.type_only,
        }
    }

    /// The runtime symbols the module uses, in the order of their first use.
    pub fn list_runtime_symbols(&self) -> Vec<RuntimeSymbol> {
        self.runtime_symbols
            .borrow()
            .iter()
            .map(|(symbol, _)| *symbol)
            .collect()
    }
}
