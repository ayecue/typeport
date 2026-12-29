use oxc_ast::ast::{
    BindingIdentifier, BindingPattern, ClassBody, ClassElement, ClassHeritage, ClassType,
    Declaration, ExportSpecifier, Expression, FunctionType, ImportDeclarationSpecifier,
    ImportOrExportKind, ModuleExportName, PropertyKey, Statement, StringLiteral, TSEnumBody,
    TSEnumMember, TSEnumMemberName, TSInterfaceBody, TSInterfaceHeritage,
    TSNamespaceDeclarationBody, TSNamespaceDeclarationKind, TSSignature, TSType,
    VariableDeclarationKind, VariableDeclarator,
};
use oxc_span::{SPAN, Span};
use typedef_schema::GENERATED_CODE_MARKER;

use super::{Parameter, Ts};

pub struct EnumMember {
    pub span: Span,
    pub name: String,
    pub value: u32,
}

pub struct InterfaceProperty<'a> {
    pub name: String,
    pub optional: bool,
    pub ty: TSType<'a>,
}

pub struct Import {
    pub name: String,
    pub alias: Option<String>,
    pub type_only: bool,
}

impl Import {
    pub fn new_value(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            alias: None,
            type_only: false,
        }
    }

    pub fn new_type_only(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            alias: None,
            type_only: true,
        }
    }

    #[must_use]
    pub fn with_alias(mut self, alias: impl Into<String>) -> Self {
        self.alias = Some(alias.into());

        self
    }
}

impl<'a> Ts<'a> {
    fn create_binding(&self, name: &str) -> BindingIdentifier<'a> {
        BindingIdentifier::new(SPAN, self.allocate_text(name), self)
    }

    fn export(&self, span: Span, declaration: Declaration<'a>) -> Statement<'a> {
        Statement::new_export_declaration(span, declaration, self)
    }

    /// Type-only bindings use `import type`, which emits no runtime import.
    pub fn create_import(&self, names: Vec<Import>, source: &str) -> Statement<'a> {
        let type_only = !names.is_empty() && names.iter().all(|import| import.type_only);
        let specifiers = names.into_iter().map(|import| {
            let local_name = import.alias.as_deref().unwrap_or(&import.name);

            ImportDeclarationSpecifier::new_import_specifier(
                SPAN,
                ModuleExportName::new_identifier_name(SPAN, self.allocate_text(&import.name), self),
                self.create_binding(local_name),
                if import.type_only && !type_only {
                    ImportOrExportKind::Type
                } else {
                    ImportOrExportKind::Value
                },
                self,
            )
        });

        Statement::new_import_declaration(
            SPAN,
            Some(self.allocate_vec(specifiers)),
            StringLiteral::new(SPAN, self.allocate_text(source), None, self),
            None,
            None,
            if type_only {
                ImportOrExportKind::Type
            } else {
                ImportOrExportKind::Value
            },
            self,
        )
    }

    /// A runtime without the contract marker fails to typecheck and to load.
    pub fn create_marker_imports(&self, packages: &[(&str, &str)]) -> Vec<Statement<'a>> {
        self.create_versioned_marker_imports(packages, |_| GENERATED_CODE_MARKER)
    }

    pub fn create_versioned_marker_imports(
        &self,
        packages: &[(&str, &str)],
        marker_for: impl Fn(&str) -> &'static str,
    ) -> Vec<Statement<'a>> {
        let mut statements = Vec::new();
        let mut aliases = Vec::new();

        for (package, specifier) in packages {
            let marker = marker_for(package);
            let alias = self.allocate_name(&Self::create_marker_alias(package, marker));
            let specifier_node = ImportDeclarationSpecifier::new_import_specifier(
                SPAN,
                ModuleExportName::new_identifier_name(SPAN, self.allocate_text(marker), self),
                self.create_binding(&alias),
                ImportOrExportKind::Value,
                self,
            );

            statements.push(Statement::new_import_declaration(
                SPAN,
                Some(self.allocate_vec([specifier_node])),
                StringLiteral::new(SPAN, self.allocate_text(specifier), None, self),
                None,
                None,
                ImportOrExportKind::Value,
                self,
            ));
            aliases.push(self.create_id(&alias));
        }

        if !aliases.is_empty() {
            statements.push(self.create_expression_statement(self.create_array_literal(aliases)));
        }

        statements
    }

    fn create_marker_alias(package: &str, marker: &str) -> String {
        let name = package.rsplit('/').next().unwrap_or(package);
        let version_suffix = marker.trim_start_matches("GENERATED_CODE");

        format!("{}{version_suffix}", name.to_uppercase().replace('-', "_"))
    }

    pub fn create_namespace_import(&self, namespace: &str, source: &str) -> Statement<'a> {
        let specifier = ImportDeclarationSpecifier::new_import_namespace_specifier(
            SPAN,
            self.create_binding(namespace),
            self,
        );

        Statement::new_import_declaration(
            SPAN,
            Some(self.allocate_vec([specifier])),
            StringLiteral::new(SPAN, self.allocate_text(source), None, self),
            None,
            None,
            ImportOrExportKind::Value,
            self,
        )
    }

    pub fn create_export_all(&self, source: &str) -> Statement<'a> {
        Statement::new_export_all_declaration(
            SPAN,
            None,
            StringLiteral::new(SPAN, self.allocate_text(source), None, self),
            None,
            ImportOrExportKind::Value,
            self,
        )
    }

    pub fn create_export_from(&self, names: &[String], source: &str) -> Statement<'a> {
        let specifiers = names.iter().map(|name| {
            ExportSpecifier::new(
                SPAN,
                ModuleExportName::new_identifier_name(SPAN, self.allocate_text(name), self),
                ModuleExportName::new_identifier_name(SPAN, self.allocate_text(name), self),
                ImportOrExportKind::Value,
                self,
            )
        });

        Statement::new_export_from_declaration(
            SPAN,
            self.allocate_vec(specifiers),
            StringLiteral::new(SPAN, self.allocate_text(source), None, self),
            ImportOrExportKind::Value,
            None,
            self,
        )
    }

    pub fn create_namespace_export(&self, namespace: &str, source: &str) -> Statement<'a> {
        Statement::new_export_all_declaration(
            SPAN,
            Some(ModuleExportName::new_identifier_name(
                SPAN,
                self.allocate_text(namespace),
                self,
            )),
            StringLiteral::new(SPAN, self.allocate_text(source), None, self),
            None,
            ImportOrExportKind::Value,
            self,
        )
    }

    pub fn create_class(
        &self,
        span: Span,
        name: &str,
        is_abstract: bool,
        base: Option<(Expression<'a>, Vec<TSType<'a>>)>,
        members: Vec<ClassElement<'a>>,
    ) -> Statement<'a> {
        let heritage = base.map(|(class, arguments)| {
            ClassHeritage::new(class, self.create_type_arguments(arguments), self)
        });
        let declaration = Declaration::new_class_declaration(
            SPAN,
            ClassType::ClassDeclaration,
            self.allocate_vec([]),
            Some(self.create_binding(name)),
            None,
            heritage,
            self.allocate_vec([]),
            ClassBody::boxed(SPAN, self.allocate_vec(members), self),
            is_abstract,
            false,
            self,
        );

        self.export(span, declaration)
    }

    pub fn create_enumeration(
        &self,
        span: Span,
        name: &str,
        members: Vec<EnumMember>,
    ) -> Statement<'a> {
        let members = members.into_iter().map(|member| {
            TSEnumMember::new(
                member.span,
                TSEnumMemberName::new_identifier(SPAN, self.allocate_text(&member.name), self),
                Some(self.create_number_literal(member.value)),
                self,
            )
        });
        let declaration = Declaration::new_ts_enum_declaration(
            SPAN,
            self.create_binding(name),
            TSEnumBody::new(SPAN, self.allocate_vec(members), self),
            false,
            false,
            self,
        );

        self.export(span, declaration)
    }

    pub fn create_namespace(&self, name: &str, body: Vec<Statement<'a>>) -> Statement<'a> {
        let declaration = Declaration::new_ts_namespace_declaration(
            SPAN,
            self.create_binding(name),
            TSNamespaceDeclarationBody::new_ts_module_block(
                SPAN,
                self.allocate_vec([]),
                self.allocate_vec(body),
                self,
            ),
            TSNamespaceDeclarationKind::Namespace,
            false,
            self,
        );

        self.export(SPAN, declaration)
    }

    pub fn create_interface(
        &self,
        name: &str,
        properties: Vec<InterfaceProperty<'a>>,
    ) -> Statement<'a> {
        self.create_interface_extension(name, None, properties)
    }

    pub fn create_interface_extension(
        &self,
        name: &str,
        base: Option<&str>,
        properties: Vec<InterfaceProperty<'a>>,
    ) -> Statement<'a> {
        let signatures = properties.into_iter().map(|property| {
            TSSignature::new_ts_property_signature(
                SPAN,
                false,
                property.optional,
                false,
                PropertyKey::new_static_identifier(SPAN, self.allocate_text(&property.name), self),
                Some(self.create_annotation(property.ty)),
                self,
            )
        });
        let extends = base
            .map(|base| TSInterfaceHeritage::new(SPAN, self.create_type_name(base), None, self));
        let declaration = Declaration::new_ts_interface_declaration(
            SPAN,
            self.create_binding(name),
            None,
            self.allocate_vec(extends),
            TSInterfaceBody::boxed(SPAN, self.allocate_vec(signatures), self),
            false,
            self,
        );

        self.export(SPAN, declaration)
    }

    pub fn create_exported_function(
        &self,
        name: &str,
        parameters: Vec<Parameter<'a>>,
        return_type: TSType<'a>,
        body: Vec<Statement<'a>>,
    ) -> Statement<'a> {
        let function = self.create_function(
            FunctionType::FunctionDeclaration,
            Some(name),
            Vec::new(),
            parameters,
            Some(return_type),
            Some(body),
        );

        self.export(SPAN, Declaration::FunctionDeclaration(function))
    }

    pub fn create_exported_const(
        &self,
        span: Span,
        name: &str,
        value: Expression<'a>,
    ) -> Statement<'a> {
        self.create_exported_typed_const(span, name, None, value)
    }

    pub fn create_exported_typed_const(
        &self,
        span: Span,
        name: &str,
        ty: Option<TSType<'a>>,
        value: Expression<'a>,
    ) -> Statement<'a> {
        let declarator = VariableDeclarator::new(
            SPAN,
            BindingPattern::new_binding_identifier(SPAN, self.allocate_text(name), self),
            ty.map(|ty| self.create_annotation(ty)),
            Some(value),
            false,
            self,
        );
        let declaration = Declaration::new_variable_declaration(
            SPAN,
            VariableDeclarationKind::Const,
            self.allocate_vec([declarator]),
            false,
            self,
        );

        self.export(span, declaration)
    }
}
