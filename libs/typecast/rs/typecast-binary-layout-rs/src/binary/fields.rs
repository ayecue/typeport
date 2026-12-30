use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Ident;
use typecast_binary_layout::{
    Bit, BitField, BlockPlan, FieldPlan, FieldValue, FieldsPlan, FixedField, FlagWidth,
    IntEncoding, Presence, TagWidth, TypeContent,
};
use typedef_rs::runtime::{
    STD_ERR, STD_NONE, STD_SOME, TYPEDEF_BYTES, TYPEDEF_VALIDATABLE, TYPEDEF_VALIDATION,
};
use typedef_rs::{ElseBranch, MatchBranchTable, RustDeclarationBuilder, RustIdent, ToLiteral};
use typedef_schema::{Field, FillSource, NumberKind, TypeRef, TypeShape};

use crate::CodecRefTable;
use crate::type_mapper::{BinaryTypeMapper, Form};

/// How a codec reaches a field's value.
#[derive(Clone)]
pub enum FieldAccess {
    /// A place the codec borrows, such as `self.length`.
    Place(TokenStream2),
    /// A variable that already refers to the value, such as a binding of a variant's field.
    Reference(TokenStream2),
}

impl FieldAccess {
    fn generate_reference(&self) -> TokenStream2 {
        match self {
            Self::Place(place) => quote!(&#place),
            Self::Reference(reference) => reference.clone(),
        }
    }

    fn generate_value(&self) -> TokenStream2 {
        match self {
            Self::Place(place) => place.clone(),
            Self::Reference(reference) => quote!(*#reference),
        }
    }

    /// The receiver of a method call, which borrows it.
    fn generate_receiver(&self) -> TokenStream2 {
        match self {
            Self::Place(expression) | Self::Reference(expression) => expression.clone(),
        }
    }
}

pub struct FieldsCodec<'a> {
    types: &'a BinaryTypeMapper<'a>,
    plan: &'a FieldsPlan<'a>,
    form: Form,
}

impl<'a> FieldsCodec<'a> {
    pub fn new(types: &'a BinaryTypeMapper<'a>, plan: &'a FieldsPlan<'a>, form: Form) -> Self {
        Self { types, plan, form }
    }

    fn resolve_access(
        &self,
        field: &FieldPlan<'_>,
        access: &impl Fn(&Field) -> FieldAccess,
    ) -> FieldAccess {
        if field.flatten_path.is_empty() {
            return access(field.field);
        }

        let root_name = field.flatten_path[0].field_name;
        let root_field = self
            .plan
            .direct_fields
            .iter()
            .copied()
            .find(|candidate| candidate.name == root_name)
            .expect("flatten root is a direct field");
        let mut expr = access(root_field).generate_receiver();

        for segment in &field.flatten_path[1..] {
            let ident = segment.field_name.to_snake_ident();

            expr = quote!(#expr.#ident);
        }

        let leaf = field.field.name.to_snake_ident();

        FieldAccess::Place(quote!(#expr.#leaf))
    }

    /// A flattened struct owns its strings and lists, even if the message has `Form::Reference`.
    fn field_form(&self, field: &FieldPlan<'_>) -> Form {
        if self.form == Form::Reference && !field.flatten_path.is_empty() {
            Form::Value
        } else {
            self.form
        }
    }

    fn binding_ident(field: &FieldPlan<'_>) -> Ident {
        if field.flatten_path.is_empty() {
            return field.field.name.to_binding_ident();
        }

        let mut combined = String::new();

        for seg in &field.flatten_path {
            combined.push_str(seg.field_name);
            combined.push('_');
        }

        combined.push_str(&field.field.name);

        combined.to_binding_ident()
    }

    pub fn generate_write(&self, access: impl Fn(&Field) -> FieldAccess) -> TokenStream2 {
        let blocks = self.plan.blocks.iter().map(|block| {
            let flags = if block.flags.is_empty() {
                TokenStream2::new()
            } else {
                let units = self.types.codec().generate_flag_units(block.flags.len());
                let write_flags = self.types.codec().generate_flags_write();
                let sets = block.fields.iter().map(|field| {
                    let field_access = self.resolve_access(field, &access);

                    self.generate_header_assignments(field, &field_access)
                });

                quote! {
                    #units
                    #(#sets)*
                    #write_flags
                }
            };

            let fixed_writes = block.fixed_fields.iter().map(|fixed| {
                let field = &block.fields[fixed.index];
                let field_access = self.resolve_access(field, &access);

                self.generate_value_write(field, &field_access)
            });

            let tail_writes = block.tail_fields.iter().map(|&index| {
                let field = &block.fields[index];
                let field_access = self.resolve_access(field, &access);

                self.generate_value_write(field, &field_access)
            });

            let body_tokens = quote! {
                #flags
                #(#fixed_writes)*
                #(#tail_writes)*
            };

            match block.since {
                0 => body_tokens,
                since => {
                    let since = since.to_literal();

                    quote! {
                        if writer.minor() >= #since {
                            #body_tokens
                        }
                    }
                }
            }
        });

        quote! { #(#blocks)* }
    }

    pub fn generate_read(&self) -> TokenStream2 {
        let blocks = self.plan.blocks.iter().map(|block| {
            let body = self.generate_block_read_body(block);

            if block.since == 0 {
                return body;
            }

            let since = block.since.to_literal();

            if let [field] = block.fields.as_slice() {
                let binding = Self::binding_ident(field);
                let ty = self.types.map_field(field, self.field_form(field));
                let absent_value = self.generate_absent_value(field);
                let absent_value = ElseBranch(&absent_value);

                return quote! {
                    let #binding: #ty = if reader.minor() >= #since {
                        #body
                        #binding
                    } #absent_value;
                };
            }

            let bindings: Vec<Ident> = block.fields.iter().map(Self::binding_ident).collect();
            let absent_values = block
                .fields
                .iter()
                .map(|field| self.generate_absent_value(field));

            quote! {
                let (#(#bindings),*) = if reader.minor() >= #since {
                    #body
                    (#(#bindings),*)
                } else {
                    (#(#absent_values),*)
                };
            }
        });

        quote! { #(#blocks)* }
    }

    fn generate_block_read_body(&self, block: &BlockPlan<'_>) -> TokenStream2 {
        let is_byte_flags = self.types.codec().flag_width() == FlagWidth::BYTE;
        let flags_read = if block.flags.is_empty() {
            TokenStream2::new()
        } else {
            let units = block.flags.iter().enumerate().map(|(unit, &mask)| {
                let mask_lit = self.types.codec().generate_flag_mask(mask);
                let pair = block.canonical_pairs[unit];

                if is_byte_flags && pair != 0 {
                    let pair_lit = self.types.codec().generate_flag_mask(pair);

                    quote!(reader.read_flags_checked(#mask_lit, #pair_lit)?)
                } else {
                    quote!(reader.read_flags(#mask_lit)?)
                }
            });

            quote! { let flags = [#(#units),*]; }
        };

        // 1. Header-only fields (Flag, PackedOptionalNullableBool, PackedInt) read from `flags`.
        let header_reads = block.fields.iter().filter_map(|field| match &field.value {
            FieldValue::Flag(_)
            | FieldValue::PackedOptionalNullableBool
            | FieldValue::PackedInt { .. } => {
                let binding = Self::binding_ident(field);
                let ty = self.types.map_field(field, self.field_form(field));
                let value = self.generate_header_read(field);

                Some(quote! { let #binding: #ty = #value; })
            }
            FieldValue::Value(_) | FieldValue::Flatten { .. } => None,
        });

        // 2. Fixed-prefix fields: read in a single `reader.take(fixed_bytes)` bounds check!
        let fixed_reads = if block.fixed_fields.is_empty() {
            TokenStream2::new()
        } else if block.fixed_bytes > 0 && is_byte_flags {
            let fixed_bytes = block.fixed_bytes.to_literal();
            let reads = block.fixed_fields.iter().map(|fixed| {
                let field = &block.fields[fixed.index];
                let binding = Self::binding_ident(field);
                let ty = self.types.map_field(field, self.field_form(field));
                let value = self.generate_fixed_slice_read(field, *fixed);

                quote! { let #binding: #ty = #value; }
            });

            quote! {
                let fixed = reader.take(#fixed_bytes)?;
                #(#reads)*
            }
        } else {
            let reads = block.fixed_fields.iter().map(|fixed| {
                let field = &block.fields[fixed.index];
                let binding = Self::binding_ident(field);
                let ty = self.types.map_field(field, self.field_form(field));
                let value = self.generate_value_read(field);

                quote! { let #binding: #ty = #value; }
            });

            quote! { #(#reads)* }
        };

        // 3. Variable/optional tail fields read sequentially from `reader`.
        let tail_reads = block.tail_fields.iter().map(|&index| {
            let field = &block.fields[index];
            let binding = Self::binding_ident(field);
            let ty = self.types.map_field(field, self.field_form(field));
            let value = self.generate_value_read(field);

            quote! { let #binding: #ty = #value; }
        });

        quote! {
            #flags_read
            #(#header_reads)*
            #fixed_reads
            #(#tail_reads)*
        }
    }

    fn generate_fixed_slice_read(&self, field: &FieldPlan<'_>, fixed: FixedField) -> TokenStream2 {
        let [typedef_bytes, typedef_validatable, typedef_validation] = self
            .types
            .rust()
            .runtime()
            .items([TYPEDEF_BYTES, TYPEDEF_VALIDATABLE, TYPEDEF_VALIDATION]);
        let CodecRefTable {
            error,
            decode_failure,
            ..
        } = self.types.codec_items();
        let FieldValue::Value(shape) = &field.value else {
            unreachable!("fixed_fields only contains Value fields");
        };
        let start = fixed.offset;
        let end = fixed.offset + fixed.size;
        let wrap_validation = |raw_expr: TokenStream2, needs_val: bool| -> TokenStream2 {
            if !needs_val || !self.types.validation().requires(shape) {
                return raw_expr;
            }

            let validation = self.types.validation().generate_validation(shape);
            let prepends = Self::generate_prepend_positions(&field.validation_path());

            quote! {{
                const VALIDATION: #typedef_validation = #validation;
                let value = #raw_expr;
                if reader.validates() {
                    #typedef_validatable::validate(&value, &VALIDATION)
                        .map_err(#error::from)
                        #prepends?;
                }
                value
            }}
        };

        let idx = |delta: usize| proc_macro2::Literal::usize_unsuffixed(start + delta);
        let s0 = idx(0);
        let s1 = idx(1);
        let s2 = idx(2);
        let s3 = idx(3);
        let s4 = idx(4);
        let s5 = idx(5);
        let s6 = idx(6);
        let s7 = idx(7);
        let end_lit = proc_macro2::Literal::usize_unsuffixed(end);

        match shape {
            TypeShape::Number(kind, bounds) => {
                let encoding = IntEncoding::resolve(*kind, bounds);
                let ty = self.types.map_number(*kind);
                let raw_expr = match encoding {
                    IntEncoding::Constant(value) => {
                        return quote!(#ty::try_from(#value).expect("constant in range"));
                    }
                    IntEncoding::FixedU8 { min: 0 } if *kind == NumberKind::U8 => {
                        quote!(fixed[#s0])
                    }
                    IntEncoding::FixedU8 { min } => {
                        if min == 0 {
                            quote! {
                                #ty::try_from(i128::from(fixed[#s0]))
                                    .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                            }
                        } else {
                            quote! {
                                #ty::try_from(i128::from(fixed[#s0]) + #min)
                                    .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                            }
                        }
                    }
                    IntEncoding::FixedI8 => quote!(fixed[#s0].cast_signed()),
                    IntEncoding::FixedU16 { min } => {
                        let raw_u16 = quote!(u16::from_le_bytes([fixed[#s0], fixed[#s1]]));

                        if min == 0 {
                            quote! {
                                #ty::try_from(i128::from(#raw_u16))
                                    .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                            }
                        } else {
                            quote! {
                                #ty::try_from(i128::from(#raw_u16) + #min)
                                    .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                            }
                        }
                    }
                    IntEncoding::Fixed32 => {
                        let fixed32 = self.types.map_number(NumberKind::Fixed32);

                        quote!(#fixed32(u32::from_le_bytes([fixed[#s0], fixed[#s1], fixed[#s2], fixed[#s3]])))
                    }
                    IntEncoding::Fixed64 => {
                        let fixed64 = self.types.map_number(NumberKind::Fixed64);

                        quote!(#fixed64(u64::from_le_bytes([
                            fixed[#s0], fixed[#s1], fixed[#s2], fixed[#s3],
                            fixed[#s4], fixed[#s5], fixed[#s6], fixed[#s7],
                        ])))
                    }
                    IntEncoding::F32 => {
                        quote!(f32::from_le_bytes([fixed[#s0], fixed[#s1], fixed[#s2], fixed[#s3]]))
                    }
                    IntEncoding::F64 => {
                        quote!(f64::from_le_bytes([
                            fixed[#s0], fixed[#s1], fixed[#s2], fixed[#s3],
                            fixed[#s4], fixed[#s5], fixed[#s6], fixed[#s7],
                        ]))
                    }
                    _ => unreachable!("non-fixed int cannot appear in fixed_fields"),
                };

                wrap_validation(raw_expr, true)
            }
            TypeShape::Bytes(_) => {
                if self.form == Form::Ref {
                    quote!(&fixed[#s0..#end_lit])
                } else {
                    quote!(#typedef_bytes(fixed[#s0..#end_lit].to_vec()))
                }
            }
            TypeShape::Enumeration(name) => {
                let plan = self
                    .types
                    .layout()
                    .find_type(name)
                    .expect("enum plan exists");
                let TypeContent::Enumeration(enumeration) = &plan.content else {
                    unreachable!("enum type plan");
                };
                let width = enumeration
                    .tag
                    .constant_width()
                    .expect("fixed enum has constant width");
                let ty = self.types.rust().map_declared_type(name);
                let std_err = self.types.rust().runtime().item(STD_ERR);

                if width == TagWidth::Zero {
                    let only = enumeration.members[0].member.name.to_pascal_ident();

                    return quote!(#ty::#only);
                }

                let ordinal = match width {
                    TagWidth::Zero => unreachable!(),
                    TagWidth::U8 => quote!(u32::from(fixed[#s0])),
                    TagWidth::U16 => {
                        quote!(u32::from(u16::from_le_bytes([fixed[#s0], fixed[#s1]])))
                    }
                    TagWidth::U32 => quote!(u32::from_le_bytes([
                        fixed[#s0],
                        fixed[#s1],
                        fixed[#s2],
                        fixed[#s3],
                    ])),
                };

                if enumeration.is_positional() {
                    quote! {
                        #ty::try_from(#ordinal).map_err(|value| #error::Decode(#decode_failure::UnknownMember { value, name: #name }))?
                    }
                } else {
                    let branches = enumeration.members.iter().map(|member| {
                        let ord = member.ordinal.to_literal();
                        let ident = member.member.name.to_pascal_ident();

                        quote!(#ord => #ty::#ident,)
                    });

                    quote! {
                        match #ordinal {
                            #(#branches)*
                            value => return #std_err(#error::Decode(#decode_failure::UnknownMember { value, name: #name })),
                        }
                    }
                }
            }
            _ => unreachable!("unsupported fixed_field shape"),
        }
    }

    fn generate_prepend_positions(path: &[usize]) -> TokenStream2 {
        let calls = path.iter().rev().map(|&pos| {
            let pos = pos.to_literal();

            quote!(.map_err(|error| error.prepend_field_position(#pos)))
        });

        quote!(#(#calls)*)
    }

    fn generate_absent_value(&self, field: &FieldPlan<'_>) -> TokenStream2 {
        let std_none = self.types.rust().runtime().item(STD_NONE);
        let Some(fill) = &field.field.fill else {
            return match &field.default {
                Some(default) => {
                    self.types
                        .map_form_value(default, &field.ty, self.field_form(field))
                }
                None => quote!(#std_none),
            };
        };
        let schema = self.types.rust().schema();
        let map_literal = |literal| {
            let value = schema
                .resolve_value(literal, &field.field.ty)
                .expect("a fill literal has the field's type");

            self.types
                .map_form_value(&value, &field.ty, self.field_form(field))
        };

        match fill {
            FillSource::Constant(literal) => map_literal(literal),
            FillSource::Copy(source) => {
                let source_field = self
                    .plan
                    .fields()
                    .find(|candidate| {
                        candidate.field.name == *source
                            && candidate.flatten_path == field.flatten_path
                    })
                    .expect("a fill source is a field of the same struct");
                let source = Self::binding_ident(source_field);

                if self
                    .types
                    .is_copy(&source_field.ty, self.field_form(source_field))
                {
                    quote!(#source)
                } else {
                    quote!(#source.clone())
                }
            }
            FillSource::Map {
                field: source,
                values,
            } => {
                let source_field_plan = self
                    .plan
                    .fields()
                    .find(|candidate| {
                        candidate.field.name == *source
                            && candidate.flatten_path == field.flatten_path
                    })
                    .expect("a fill source is a field of the same struct");
                let source_field = source_field_plan.field;
                let source_shape = schema.resolve_shape(&source_field.ty);
                let binding = Self::binding_ident(source_field_plan);
                let branches = values.iter().map(|(from, to)| {
                    let from = schema
                        .resolve_value(from, &source_field.ty)
                        .expect("a map key has the source field's type");
                    let pattern = self.types.rust().map_value(&from, &source_shape);

                    (from, pattern, map_literal(to))
                });

                MatchBranchTable::generate_map(&binding, branches)
            }
        }
    }

    pub fn generate_owned_initializers(
        &self,
        form: Form,
        access: impl Fn(&Field) -> TokenStream2,
    ) -> TokenStream2 {
        let schema = self.types.rust().schema();
        let fields = self.plan.direct_fields.iter().map(|field| {
            let ident = field.name.to_snake_ident();
            let value = access(field);
            let shape = schema.resolve_shape(&field.ty);
            let owned_expr = if field.optional {
                self.types.to_owned_optional_value(&value, &shape, form)
            } else {
                self.types.to_owned_value(&value, &shape, form)
            };

            RustDeclarationBuilder::generate_field_init(&ident, &owned_expr)
        });

        quote! { #(#fields),* }
    }

    pub fn generate_initializers(&self) -> TokenStream2 {
        self.generate_struct_initializers(&self.plan.direct_fields, &[])
    }

    fn generate_struct_initializers(&self, fields: &[&Field], prefix: &[&str]) -> TokenStream2 {
        let schema = self.types.rust().schema();
        let inits = fields.iter().map(|field| {
            let ident = field.name.to_snake_ident();

            if field.flatten
                && let TypeRef::Declaration(struct_name) = &field.ty
                && let Some(decl) = schema.find_declaration(struct_name)
                && decl.origin.is_none()
            {
                let mut next_prefix = prefix.to_vec();

                next_prefix.push(&field.name);

                let inner_fields = schema.resolve_struct_fields(decl);
                let inner_inits = self.generate_struct_initializers(&inner_fields, &next_prefix);
                let struct_ty = if self.form == Form::Ref
                    && !self.types.is_plain(&TypeShape::Struct(struct_name))
                {
                    let ref_ty = self.types.map_declared_ref(struct_name);
                    // Strip `<'a>` for struct literal constructor path.
                    let plain_path = self
                        .types
                        .rust()
                        .map_declared_item(struct_name, <str as crate::RefIdent>::to_ref_ident);
                    let _ = ref_ty;

                    if self.types.is_local_declaration(struct_name) {
                        let ref_ident = crate::RefIdent::to_ref_ident(
                            typedef_schema::Import::strip_alias(struct_name),
                        );

                        quote!(#ref_ident)
                    } else {
                        plain_path
                    }
                } else {
                    self.types.rust().map_declared_type(struct_name)
                };

                return RustDeclarationBuilder::generate_field_init(
                    &ident,
                    &quote!(#struct_ty { #inner_inits }),
                );
            }

            let binding = if prefix.is_empty() {
                field.name.to_binding_ident()
            } else {
                let mut combined = String::new();

                for seg in prefix {
                    combined.push_str(seg);
                    combined.push('_');
                }

                combined.push_str(&field.name);

                combined.to_binding_ident()
            };

            RustDeclarationBuilder::generate_field_init(&ident, &quote!(#binding))
        });

        quote! { #(#inits),* }
    }

    fn find_flag(field: &FieldPlan<'_>) -> Option<Bit> {
        match field.value {
            FieldValue::Flag(bit) => Some(bit),
            _ => None,
        }
    }

    fn generate_header_assignments(
        &self,
        field: &FieldPlan<'_>,
        access: &FieldAccess,
    ) -> TokenStream2 {
        let [std_some, std_none] = self.types.rust().runtime().items([STD_SOME, STD_NONE]);
        let CodecRefTable {
            error,
            encode_failure,
            ..
        } = self.types.codec_items();

        if let Presence::OptionalNullableBool(bits) = field.presence {
            let BitField { unit, shift, .. } = bits;
            let unit = unit.to_literal();
            let shift = shift.to_literal();
            let acc = access.generate_reference();
            let shift_expr = if bits.shift == 0 {
                quote!(code)
            } else {
                quote!(code << #shift)
            };
            let is_byte = self.types.codec().flag_width() == FlagWidth::BYTE;
            let code_ty = if is_byte { quote!(u8) } else { quote!(u16) };

            return quote! {
                let code: #code_ty = match #acc {
                    #std_none => 0,
                    #std_some(#std_none) => 1,
                    #std_some(#std_some(false)) => 2,
                    #std_some(#std_some(true)) => 3,
                };
                flags[#unit] |= #shift_expr;
            };
        }

        if let FieldValue::PackedInt {
            bits, min, span, ..
        } = field.value
        {
            let BitField { unit, shift, .. } = bits;
            let unit = unit.to_literal();
            let shift = shift.to_literal();
            let val = access.generate_value();
            let is_byte = self.types.codec().flag_width() == FlagWidth::BYTE;
            let cast_ty = if is_byte { quote!(u8) } else { quote!(u16) };
            let span_lit = if is_byte {
                quote!(#span)
            } else {
                let s = u16::from(span);

                quote!(#s)
            };
            let diff = if min == 0 {
                quote!(i128::from(#val))
            } else {
                quote!(i128::from(#val) - #min)
            };
            let shifted = if bits.shift == 0 {
                quote!(packed)
            } else {
                quote!(packed << #shift)
            };

            return quote! {
                let packed = #cast_ty::try_from(#diff)
                    .ok()
                    .filter(|&value| value <= #span_lit)
                    .ok_or(#error::Encode(#encode_failure::OutOfRange))?;
                flags[#unit] |= #shifted;
            };
        }

        let leaf = |value: &FieldAccess| match Self::find_flag(field) {
            Some(bit) => {
                let set = self.generate_flag_assignment(bit);
                let value = value.generate_value();

                quote! { if #value { #set } }
            }
            None => TokenStream2::new(),
        };
        let flag = Self::find_flag(field).is_some();
        let present_value = FieldAccess::Reference(quote!(value));
        let non_null = |value: &FieldAccess| match field.presence.non_null_bit() {
            Some(bit) => {
                let set = self.generate_flag_assignment(bit);

                self.generate_if_some(value, flag, &set, &leaf(&present_value))
            }
            None => leaf(value),
        };

        match field.presence.present_bit() {
            Some(bit) => {
                let set = self.generate_flag_assignment(bit);
                let uses_value = flag || field.presence.non_null_bit().is_some();

                self.generate_if_some(access, uses_value, &set, &non_null(&present_value))
            }
            None => non_null(access),
        }
    }

    fn generate_header_read(&self, field: &FieldPlan<'_>) -> TokenStream2 {
        let [std_some, std_none, typedef_validatable, typedef_validation] = self
            .types
            .rust()
            .runtime()
            .items([STD_SOME, STD_NONE, TYPEDEF_VALIDATABLE, TYPEDEF_VALIDATION]);
        let CodecRefTable {
            error,
            decode_failure,
            ..
        } = self.types.codec_items();

        if let Presence::OptionalNullableBool(bits) = field.presence {
            let unit = bits.unit.to_literal();
            let shift = bits.shift.to_literal();
            let shifted = if bits.shift == 0 {
                quote!(flags[#unit] & 3)
            } else {
                quote!((flags[#unit] >> #shift) & 3)
            };

            return quote! {
                match #shifted {
                    0 => #std_none,
                    1 => #std_some(#std_none),
                    2 => #std_some(#std_some(false)),
                    _ => #std_some(#std_some(true)),
                }
            };
        }

        if let FieldValue::PackedInt {
            kind, bits, min, ..
        } = field.value
        {
            let unit = bits.unit.to_literal();
            let shift = bits.shift.to_literal();
            let mask = self.types.codec().generate_flag_mask(bits.value_mask());
            let raw = if bits.shift == 0 {
                quote!(flags[#unit] & #mask)
            } else {
                quote!((flags[#unit] >> #shift) & #mask)
            };
            let ty = self.types.map_number(kind);
            let reconstructed = if min == 0 {
                quote! {
                    #ty::try_from(i128::from(#raw))
                        .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                }
            } else {
                quote! {
                    #ty::try_from(i128::from(#raw) + #min)
                        .map_err(|_| #error::Decode(#decode_failure::IntegerOverflow))?
                }
            };

            if self.types.validation().requires(&field.ty) {
                let validation = self.types.validation().generate_validation(&field.ty);
                let prepends = Self::generate_prepend_positions(&field.validation_path());

                return quote! {{
                    const VALIDATION: #typedef_validation = #validation;
                    let value = #reconstructed;
                    if reader.validates() {
                        #typedef_validatable::validate(&value, &VALIDATION)
                            .map_err(#error::from)
                            #prepends?;
                    }
                    value
                }};
            }

            return reconstructed;
        }

        let bit = Self::find_flag(field).expect("header read is Flag, PackedBool, or PackedInt");
        let leaf = self.generate_flag_test(bit);
        let non_null = match field.presence.non_null_bit() {
            Some(bit) => self.generate_when_set(bit, &leaf),
            None => leaf,
        };

        match field.presence.present_bit() {
            Some(bit) => self.generate_when_set(bit, &non_null),
            None => non_null,
        }
    }

    fn generate_if_some(
        &self,
        option: &FieldAccess,
        uses_value: bool,
        set: &TokenStream2,
        inner: &TokenStream2,
    ) -> TokenStream2 {
        let std_some = self.types.rust().runtime().item(STD_SOME);

        if uses_value {
            let option = option.generate_reference();

            quote! { if let #std_some(value) = #option { #set #inner } }
        } else {
            let option = option.generate_receiver();

            quote! { if #option.is_some() { #set } }
        }
    }

    fn generate_value_write(&self, field: &FieldPlan<'_>, access: &FieldAccess) -> TokenStream2 {
        let std_some = self.types.rust().runtime().item(STD_SOME);

        match &field.value {
            FieldValue::Flag(_)
            | FieldValue::PackedOptionalNullableBool
            | FieldValue::PackedInt { .. } => return TokenStream2::new(),
            FieldValue::Value(_) | FieldValue::Flatten { .. } => {}
        }

        let leaf = |value: &FieldAccess| {
            let value = value.generate_reference();

            self.types.import_minors().generate_write(
                &field.field.ty,
                self.types.generate_encode(field.ty.non_null(), &value),
            )
        };
        let present_value = FieldAccess::Reference(quote!(value));
        let pattern = match (field.presence.present_bit(), field.presence.non_null_bit()) {
            (None, None) => return leaf(access),
            (Some(_), Some(_)) => quote!(#std_some(#std_some(value))),
            _ => quote!(#std_some(value)),
        };
        let leaf = leaf(&present_value);
        let access = access.generate_reference();

        quote! { if let #pattern = #access { #leaf } }
    }

    fn generate_value_read(&self, field: &FieldPlan<'_>) -> TokenStream2 {
        let mut leaf = self.types.import_minors().generate_read(
            &field.field.ty,
            self.types.generate_validated_read(
                field.ty.non_null(),
                Some(field.position),
                self.field_form(field),
            ),
        );

        if !field.flatten_path.is_empty() && self.types.validation().requires(field.ty.non_null()) {
            let [std_ok, std_result] = self
                .types
                .rust()
                .runtime()
                .items([typedef_rs::runtime::STD_OK, typedef_rs::runtime::STD_RESULT]);
            let CodecRefTable { reader, error, .. } = self.types.codec_items();
            let lifetime = if self.form == Form::Ref {
                quote!('a)
            } else {
                quote!('_)
            };
            let outer_positions: Vec<usize> =
                field.flatten_path.iter().map(|seg| seg.position).collect();
            let prepends = Self::generate_prepend_positions(&outer_positions);

            leaf = quote! {
                (|reader: &mut #reader<#lifetime>| -> #std_result<_, #error> {
                    #std_ok(#leaf)
                })(reader)
                #prepends?
            };
        }

        let non_null = match field.presence.non_null_bit() {
            Some(bit) => self.generate_when_set(bit, &leaf),
            None => leaf,
        };

        match field.presence.present_bit() {
            Some(bit) => self.generate_when_set(bit, &non_null),
            None => non_null,
        }
    }

    fn generate_flag_assignment(&self, bit: Bit) -> TokenStream2 {
        let Bit { unit, mask } = bit;
        let unit = unit.to_literal();
        let mask = self.types.codec().generate_flag_mask(mask);

        quote! { flags[#unit] |= #mask; }
    }

    fn generate_flag_test(&self, bit: Bit) -> TokenStream2 {
        let Bit { unit, mask } = bit;
        let unit = unit.to_literal();
        let mask = self.types.codec().generate_flag_mask(mask);

        quote! { flags[#unit] & #mask != 0 }
    }

    fn generate_when_set(&self, bit: Bit, value: &TokenStream2) -> TokenStream2 {
        let [std_some, std_none] = self.types.rust().runtime().items([STD_SOME, STD_NONE]);
        let flag_test = self.generate_flag_test(bit);

        quote! {
            if #flag_test {
                #std_some(#value)
            } else {
                #std_none
            }
        }
    }
}
