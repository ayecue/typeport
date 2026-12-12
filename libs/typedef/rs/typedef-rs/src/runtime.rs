use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Ident, Span, TokenStream};
use quote::{ToTokens, quote};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum ItemForm {
    /// In Rust's prelude: written bare, without a `use`.
    Prelude,
    /// Written bare after a `use` at the top of the module.
    Import,
    /// Written with its crate's path: several runtime crates export the name.
    Path,
}

/// An item of `std` or of a runtime crate that generated code names, which a module's [`RuntimeImportTable`] writes
/// with its bare name or, where a name the module declares shadows it, its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RuntimeItem {
    krate: &'static str,
    module: &'static str,
    name: &'static str,
    form: ItemForm,
}

impl RuntimeItem {
    /// `module` is the item's path inside `krate`, with `::` between segments; empty at the crate root.
    #[must_use]
    pub const fn prelude(krate: &'static str, module: &'static str, name: &'static str) -> Self {
        Self {
            krate,
            module,
            name,
            form: ItemForm::Prelude,
        }
    }

    #[must_use]
    pub const fn import(krate: &'static str, module: &'static str, name: &'static str) -> Self {
        Self {
            krate,
            module,
            name,
            form: ItemForm::Import,
        }
    }

    #[must_use]
    pub const fn path(krate: &'static str, module: &'static str, name: &'static str) -> Self {
        Self {
            krate,
            module,
            name,
            form: ItemForm::Path,
        }
    }

    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    fn generate_module_path(&self, root: &TokenStream) -> TokenStream {
        let segments = self
            .module
            .split("::")
            .filter(|segment| !segment.is_empty())
            .map(|segment| Ident::new(segment, Span::call_site()));

        quote!(#root #(::#segments)*)
    }

    fn generate_path(&self, root: &TokenStream) -> TokenStream {
        let module = self.generate_module_path(root);
        let name = Ident::new(self.name, Span::call_site());

        quote!(#module::#name)
    }

    fn generate_bare(&self) -> TokenStream {
        Ident::new(self.name, Span::call_site()).into_token_stream()
    }
}

/// Generators name runtime items through [`Self::item`]; [`RuntimeRef`] records them when `quote!` converts them to tokens.
#[derive(Debug, Default)]
pub struct RuntimeImportTable {
    module_names: RefCell<BTreeSet<String>>,
    roots: BTreeMap<&'static str, TokenStream>,
    items: RefCell<BTreeSet<RuntimeItem>>,
    token_resolution: Cell<bool>,
}

impl RuntimeImportTable {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Where the module reaches `krate` when a crate renames or re-exports it.
    #[must_use]
    pub fn with_root(mut self, krate: &'static str, root: TokenStream) -> Self {
        self.roots.insert(krate, root);

        self
    }

    /// Module item names shadow runtime items of the same name, which then use their paths.
    ///
    /// # Panics
    ///
    /// After a runtime item is converted to tokens.
    pub fn declare_names(&self, names: impl IntoIterator<Item = String>) {
        assert!(
            !self.token_resolution.get(),
            "the module declares its names before it writes a runtime item"
        );

        self.module_names.borrow_mut().extend(names);
    }

    #[must_use]
    pub fn item(&self, item: RuntimeItem) -> RuntimeRef<'_> {
        RuntimeRef { table: self, item }
    }

    #[must_use]
    pub fn items<const N: usize>(&self, items: [RuntimeItem; N]) -> [RuntimeRef<'_>; N] {
        items.map(|item| self.item(item))
    }

    /// Generates one `use` per module path, with `std` first and paths sorted.
    ///
    /// # Panics
    ///
    /// When two imported items share a name; use paths for such items.
    #[must_use]
    pub fn generate_uses(&self) -> TokenStream {
        let mut modules: BTreeMap<(bool, String), (TokenStream, Vec<&'static str>)> =
            BTreeMap::new();
        let mut names = BTreeMap::new();

        for item in self.items.borrow().iter() {
            if let Some(other) = names.insert(item.name, *item) {
                panic!(
                    "the runtime items {other:?} and {item:?} share a name; write them with their path"
                );
            }

            let module = item.generate_module_path(&self.find_root(item.krate));

            modules
                .entry((item.krate != "std", module.to_string()))
                .or_insert_with(|| (module, Vec::new()))
                .1
                .push(item.name);
        }

        let uses = modules.into_values().map(|(module, mut names)| {
            names.sort_unstable();

            let names: Vec<Ident> = names
                .into_iter()
                .map(|name| Ident::new(name, Span::call_site()))
                .collect();

            match names.as_slice() {
                [name] => quote!(use #module::#name;),
                _ => quote!(use #module::{#(#names),*};),
            }
        });

        quote!(#(#uses)*)
    }

    fn find_root(&self, krate: &'static str) -> TokenStream {
        self.roots
            .get(krate)
            .cloned()
            .unwrap_or_else(|| Ident::new(krate, Span::call_site()).into_token_stream())
    }

    fn resolve(&self, item: RuntimeItem) -> TokenStream {
        self.token_resolution.set(true);

        if item.form == ItemForm::Path || self.module_names.borrow().contains(item.name) {
            return item.generate_path(&self.find_root(item.krate));
        }

        if item.form == ItemForm::Import {
            self.items.borrow_mut().insert(item);
        }

        item.generate_bare()
    }
}

/// Records its item in `table` when converted to tokens.
#[derive(Debug, Clone, Copy)]
pub struct RuntimeRef<'t> {
    table: &'t RuntimeImportTable,
    item: RuntimeItem,
}

impl ToTokens for RuntimeRef<'_> {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        tokens.extend(self.table.resolve(self.item));
    }
}

pub const STD_OK: RuntimeItem = RuntimeItem::prelude("std", "result::Result", "Ok");
pub const STD_ERR: RuntimeItem = RuntimeItem::prelude("std", "result::Result", "Err");
pub const STD_RESULT: RuntimeItem = RuntimeItem::prelude("std", "result", "Result");
pub const STD_SOME: RuntimeItem = RuntimeItem::prelude("std", "option::Option", "Some");
pub const STD_NONE: RuntimeItem = RuntimeItem::prelude("std", "option::Option", "None");
pub const STD_OPTION: RuntimeItem = RuntimeItem::prelude("std", "option", "Option");
pub const STD_DEFAULT: RuntimeItem = RuntimeItem::prelude("std", "default", "Default");
pub const STD_CLONE: RuntimeItem = RuntimeItem::prelude("std", "clone", "Clone");
pub const STD_STRING: RuntimeItem = RuntimeItem::prelude("std", "string", "String");
pub const STD_VEC: RuntimeItem = RuntimeItem::prelude("std", "vec", "Vec");
pub const STD_FROM: RuntimeItem = RuntimeItem::prelude("std", "convert", "From");
pub const STD_TRY_FROM: RuntimeItem = RuntimeItem::prelude("std", "convert", "TryFrom");
pub const STD_FN: RuntimeItem = RuntimeItem::prelude("std", "ops", "Fn");
pub const STD_FROM_STR: RuntimeItem = RuntimeItem::import("std", "str", "FromStr");
pub const STD_INFALLIBLE: RuntimeItem = RuntimeItem::import("std", "convert", "Infallible");
pub const STD_RC: RuntimeItem = RuntimeItem::import("std", "rc", "Rc");
pub const STD_COW: RuntimeItem = RuntimeItem::import("std", "borrow", "Cow");
pub const STD_DURATION: RuntimeItem = RuntimeItem::import("std", "time", "Duration");
pub const STD_BTREE_MAP: RuntimeItem = RuntimeItem::import("std", "collections", "BTreeMap");

pub const TYPEDEF_CORE: &str = "typedef_core";
pub const TYPEDEF_VALIDATABLE: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Validatable");
pub const TYPEDEF_VALIDATION: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Validation");
pub const TYPEDEF_VALIDATION_ERROR: RuntimeItem =
    RuntimeItem::import(TYPEDEF_CORE, "", "ValidationError");
pub const TYPEDEF_METADATA: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Metadata");
pub const TYPEDEF_TAG: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Tag");
pub const TYPEDEF_TAG_VALUE: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "TagValue");
pub const TYPEDEF_TAG_FIELD: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "TagField");
pub const TYPEDEF_FIELD_METADATA: RuntimeItem =
    RuntimeItem::import(TYPEDEF_CORE, "", "FieldMetadata");
pub const TYPEDEF_FIELD_ACCESS: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "FieldAccess");
pub const TYPEDEF_AS_VALUE_REF: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "AsValueRef");
pub const TYPEDEF_VALUE_REF: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "ValueRef");
pub const TYPEDEF_RECORD_KEY: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "RecordKey");
pub const TYPEDEF_MEMBER_TEXT_ERROR: RuntimeItem =
    RuntimeItem::import(TYPEDEF_CORE, "", "MemberTextError");
pub const TYPEDEF_PATTERN: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Pattern");
pub const TYPEDEF_BYTES: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Bytes");
pub const TYPEDEF_FIXED32: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Fixed32");
pub const TYPEDEF_FIXED64: RuntimeItem = RuntimeItem::import(TYPEDEF_CORE, "", "Fixed64");
pub const TYPEDEF_MIGRATION_ERROR: RuntimeItem =
    RuntimeItem::import(TYPEDEF_CORE, "", "MigrationError");
