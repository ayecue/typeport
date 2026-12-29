mod enumeration;
pub(crate) mod metadata;
mod overlay;
pub(crate) mod owner;
pub(crate) mod property;
mod structure;
mod union;

use typedef_schema::{Field, Schema, TypeDeclaration, TypeKind, TypeShape, Value};

use crate::codec::CsCodec;
use crate::declarations::metadata::CsMetadata;
use crate::declarations::owner::CsOwner;
use crate::declarations::property::{CsProperty, PropertyForm};
use crate::names::CsNameTable;
use crate::syntax::code::CsCode;
use crate::syntax::text::{CsLiteral, CsText, CsType};

pub struct CsDeclarationBuilder<'r, 's> {
    schema: &'s Schema,
    metadata: CsMetadata<'s>,
    codecs: Vec<&'r dyn CsCodec>,
}

impl<'r, 's> CsDeclarationBuilder<'r, 's> {
    #[must_use]
    pub fn new(schema: &'s Schema) -> Self {
        Self {
            schema,
            metadata: CsMetadata::new(schema),
            codecs: Vec::new(),
        }
    }

    #[must_use]
    pub fn with_codec(mut self, codec: &'r dyn CsCodec) -> Self {
        self.codecs.push(codec);

        self
    }

    pub fn write_constants(&self, code: &mut CsCode) {
        let constants: Vec<_> = self
            .schema
            .constants()
            .iter()
            .filter(|constant| constant.origin.is_none())
            .collect();

        if constants.is_empty() {
            return;
        }

        code.write_block("public static partial class Constants", |code| {
            for constant in constants {
                code.write_docs(constant.docs.lines());

                let shape = self.schema.resolve_shape(&constant.ty);
                let value = self
                    .schema
                    .resolve_value(&constant.value, &constant.ty)
                    .expect("SchemaCheck verifies that constants match their types");
                let modifier = if matches!(
                    shape,
                    TypeShape::Number(..)
                        | TypeShape::Bool
                        | TypeShape::Char
                        | TypeShape::String(..)
                ) {
                    "const"
                } else {
                    "static readonly"
                };

                code.write_line(format!(
                    "public {modifier} {} {} = {};",
                    shape.to_cs_type(),
                    constant.name.to_pascal_name(),
                    value.to_cs_literal(&shape)
                ));
            }
        });
    }

    pub fn write_types(&self, code: &mut CsCode) {
        for declaration in self
            .schema
            .types()
            .iter()
            .filter(|declaration| declaration.origin.is_none())
        {
            code.write_line("");
            self.write_type(code, declaration);
        }
    }

    pub fn write_type(&self, code: &mut CsCode, declaration: &'s TypeDeclaration) {
        self.write_declaration(code, declaration, None);
    }

    pub fn write_types_and_codecs(
        &self,
        definitions: &mut CsCode,
        codecs: &mut CsCode,
        names: &mut CsNameTable,
    ) -> Result<(), String> {
        for declaration in self.schema.types().iter().filter(|ty| ty.origin.is_none()) {
            if matches!(declaration.kind, TypeKind::Enumeration(_)) {
                names.insert(Self::format_metadata_name(declaration))?;
            }

            definitions.write_line("");
            self.write_declaration(definitions, declaration, Some(codecs));
        }

        Ok(())
    }

    fn write_declaration(
        &self,
        code: &mut CsCode,
        declaration: &'s TypeDeclaration,
        codecs: Option<&mut CsCode>,
    ) {
        match &declaration.kind {
            TypeKind::Struct { fields, .. } => {
                self.write_structure(code, declaration, fields, codecs);
            }
            TypeKind::Union(variants) => self.write_union(code, declaration, variants, codecs),
            TypeKind::Enumeration(members) => {
                self.write_enumeration(code, declaration, members, codecs);
            }
        }
    }

    #[must_use]
    pub fn create_properties(&self, owner: &str, fields: &'s [Field]) -> Vec<CsProperty<'s>> {
        let fields = self.schema.flatten_fields(fields);
        let owner = CsOwner::new(self.schema, owner.to_owned(), fields.iter().copied());

        fields
            .into_iter()
            .map(|field| CsProperty::new(self.schema, field, &owner))
            .collect()
    }

    #[must_use]
    pub fn create_struct_properties(
        &self,
        declaration: &'s TypeDeclaration,
    ) -> Vec<CsProperty<'s>> {
        let TypeKind::Struct { fields, .. } = &declaration.kind else {
            return Vec::new();
        };
        let mut properties = self
            .schema
            .find_parent(declaration)
            .map_or_else(Vec::new, |parent| self.create_struct_properties(parent));
        let owner = CsOwner::new(
            self.schema,
            declaration.name.to_pascal_name(),
            self.schema.resolve_struct_properties(declaration),
        );

        properties.extend(
            self.schema
                .flatten_fields(fields)
                .into_iter()
                .map(|field| CsProperty::new(self.schema, field, &owner)),
        );

        properties
    }

    #[must_use]
    pub fn metadata(&self) -> &CsMetadata<'s> {
        &self.metadata
    }

    pub fn write_properties(
        code: &mut CsCode,
        owner: &str,
        properties: &[CsProperty<'_>],
        base_property_count: usize,
    ) {
        Self::write_fields(code, owner, properties, base_property_count, false);
    }

    fn write_fields(
        code: &mut CsCode,
        owner: &str,
        properties: &[CsProperty<'_>],
        base_property_count: usize,
        copy_lists: bool,
    ) {
        let trailing_omittable_count = properties
            .iter()
            .rev()
            .take_while(|property| property.is_omittable())
            .count();
        let omittable_start = properties.len() - trailing_omittable_count;
        let parameters: Vec<String> = properties
            .iter()
            .enumerate()
            .map(|(index, property)| {
                if index < omittable_start {
                    format!("{} {}", property.format_type(), property.parameter)
                } else {
                    format!(
                        "{} {} = {}",
                        Self::format_parameter_type(property),
                        property.parameter,
                        Self::format_parameter_default(property)
                    )
                }
            })
            .collect();
        let (base_properties, own_properties) = properties.split_at(base_property_count);
        let default_fields: Vec<Option<String>> = own_properties
            .iter()
            .map(|property| Self::default_field_name(property, properties))
            .collect();
        let mut wrote_default = false;

        for (property, field_name) in own_properties.iter().zip(&default_fields) {
            let Some(field_name) = field_name else {
                continue;
            };
            let Some(default) = &property.default else {
                continue;
            };
            let initializer = Self::format_readonly_default(property, default);

            code.write_line(format!(
                "private static readonly {} {field_name} = {initializer};",
                property.inner().to_cs_type()
            ));
            wrote_default = true;
        }

        if wrote_default {
            code.write_line("");
        }

        let mut head = format!("public {owner}({})", parameters.join(", "));

        if base_property_count > 0 {
            let arguments: Vec<&str> = base_properties
                .iter()
                .map(|property| property.parameter.as_str())
                .collect();

            head = format!("{head} : base({})", arguments.join(", "));
        }

        code.write_block(head, |code| {
            for (property, default_field) in own_properties.iter().zip(&default_fields) {
                let value =
                    Self::format_assigned_value(property, default_field.as_deref(), copy_lists);

                code.write_line(format!("{} = {value};", property.name));
            }
        });
        for property in own_properties {
            code.write_line("");
            code.write_docs(property.field.docs.lines());
            code.write_line(format!(
                "public {} {} {{ get; }}",
                property.format_type(),
                property.name
            ));
        }
    }

    fn format_list_copy(property: &CsProperty<'_>, value: String) -> String {
        let TypeShape::List(item, _) = property.inner() else {
            return value;
        };
        let list = format!(
            "global::System.Collections.Generic.List<{}>",
            item.to_cs_type()
        );

        match property.form() {
            PropertyForm::Mandatory => format!("new {list}({value}).AsReadOnly()"),
            PropertyForm::Optional | PropertyForm::Nullable => {
                format!("({value}) == null ? null : new {list}({value}).AsReadOnly()")
            }
            PropertyForm::OptionalNullable => format!(
                "({value}).HasValue && ({value}).Value != null ? new {}(new {list}(({value}).Value).AsReadOnly()) : ({value})",
                property.format_type()
            ),
        }
    }

    /// C# parameter defaults must be compile-time constants.
    fn format_parameter_type(property: &CsProperty<'_>) -> String {
        match (property.has_non_constant_default(), property.form()) {
            (true, PropertyForm::Mandatory) => format!("{}?", property.format_type()),
            (true, _) => format!(
                "global::Typeport.Typedef.Core.Values.Optional<{}>",
                property.format_type()
            ),
            (false, _) => property.format_type(),
        }
    }

    fn format_parameter_default(property: &CsProperty<'_>) -> String {
        match &property.default {
            Some(_) if property.has_non_constant_default() => match property.form() {
                PropertyForm::Mandatory => "null".to_owned(),
                _ => "default".to_owned(),
            },
            Some(value) if property.form() != PropertyForm::OptionalNullable => {
                property.format_value(value)
            }
            _ => "default".to_owned(),
        }
    }

    fn is_deeply_immutable_shape(shape: &TypeShape<'_>) -> bool {
        match shape {
            TypeShape::Bool
            | TypeShape::Char
            | TypeShape::String(..)
            | TypeShape::Number(..)
            | TypeShape::Enumeration(..) => true,
            TypeShape::Nullable(inner) => Self::is_deeply_immutable_shape(inner),
            TypeShape::Bytes(_)
            | TypeShape::List(..)
            | TypeShape::Record { .. }
            | TypeShape::Struct(_)
            | TypeShape::Union(_) => false,
        }
    }

    fn default_field_name(
        property: &CsProperty<'_>,
        all_properties: &[CsProperty<'_>],
    ) -> Option<String> {
        let should_hoist = match (&property.default, property.inner()) {
            (Some(Value::List(items)), TypeShape::List(item, _)) => {
                !items.is_empty() && Self::is_deeply_immutable_shape(item)
            }
            (Some(Value::Record(entries)), TypeShape::Record { key, value, .. }) => {
                entries.is_empty()
                    || (Self::is_deeply_immutable_shape(key)
                        && Self::is_deeply_immutable_shape(value))
            }
            _ => false,
        };

        if !should_hoist {
            return None;
        }

        let mut candidate = format!("default{}", property.name);

        while all_properties
            .iter()
            .any(|other| other.parameter == candidate || other.name == candidate)
        {
            candidate.push('_');
        }

        Some(candidate)
    }

    fn format_readonly_default(property: &CsProperty<'_>, default: &Value) -> String {
        let literal = property.format_value(default);

        match (default, property.inner()) {
            (Value::List(_), _) => format!("global::System.Array.AsReadOnly({literal})"),
            (Value::Record(_), TypeShape::Record { key, value, .. }) => format!(
                "new global::System.Collections.ObjectModel.ReadOnlyDictionary<{}, {}>({literal})",
                key.to_cs_type(),
                value.to_cs_type()
            ),
            _ => literal,
        }
    }

    fn format_assigned_value(
        property: &CsProperty<'_>,
        default_field: Option<&str>,
        copy_lists: bool,
    ) -> String {
        let parameter = &property.parameter;

        if copy_lists
            && let Some(field) = default_field
            && matches!(property.inner(), TypeShape::List(..))
        {
            let TypeShape::List(item, _) = property.inner() else {
                unreachable!()
            };
            let list = format!(
                "global::System.Collections.Generic.List<{}>",
                item.to_cs_type()
            );

            return match property.form() {
                PropertyForm::Mandatory => {
                    format!("{parameter} == null ? {field} : new {list}({parameter}).AsReadOnly()")
                }
                PropertyForm::Optional | PropertyForm::Nullable => format!(
                    "{parameter}.HasValue ? ({parameter}.Value == null ? null : new {list}({parameter}.Value).AsReadOnly()) : {field}"
                ),
                PropertyForm::OptionalNullable => format!(
                    "{parameter}.HasValue ? ({parameter}.Value == null ? new {}(null) : new {}(new {list}({parameter}.Value).AsReadOnly())) : new {}({field})",
                    property.format_type(),
                    property.format_type(),
                    property.format_type()
                ),
            };
        }

        let value = match property
            .default
            .as_ref()
            .filter(|_| property.has_non_constant_default())
        {
            None => parameter.clone(),
            Some(default) => {
                let default_expr =
                    default_field.map_or_else(|| property.format_value(default), str::to_owned);

                match property.form() {
                    PropertyForm::Mandatory => format!("{parameter} ?? {default_expr}"),
                    _ => format!("{parameter}.HasValue ? {parameter}.Value : {default_expr}"),
                }
            }
        };

        if copy_lists {
            Self::format_list_copy(property, value)
        } else {
            value
        }
    }

    pub fn write_arguments(code: &mut CsCode, head: &str, arguments: Vec<String>) {
        if arguments.is_empty() {
            code.write_line(format!("{head});"));

            return;
        }

        code.write_line(head);

        let count = arguments.len();

        for (index, argument) in arguments.into_iter().enumerate() {
            let end = if index + 1 == count { ");" } else { "," };

            code.write_line(format!("    {argument}{end}"));
        }
    }
}
