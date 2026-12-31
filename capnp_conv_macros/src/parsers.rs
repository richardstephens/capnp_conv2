use std::{
    collections::{hash_map, HashMap},
    mem::discriminant,
};

use proc_macro2::{Ident, TokenStream};
use quote::ToTokens;
use syn::{
    ext::IdentExt, spanned::Spanned, Attribute, Data, DataEnum, DataStruct, DeriveInput, Field,
    Fields, GenericArgument, GenericParam, Generics, LitStr, Path, PathArguments, Result, Type,
    Variant,
};

use crate::{
    models::{BoxKind, EnumInfo, FieldInfo, FieldType, FieldWrapper, ItemInfo, StructInfo},
    utils::{as_turbofish, error, is_capnp_attr, try_peel_type},
};

impl ItemInfo {
    pub fn parse_input(input: &DeriveInput) -> Result<Self> {
        match &input.data {
            Data::Struct(struct_data) => Ok(ItemInfo::Struct(StructInfo::parse_struct(
                &input.ident,
                &input.generics,
                struct_data,
            )?)),
            Data::Enum(enum_data) => Ok(ItemInfo::Enum(EnumInfo::parse_enum(
                &input.ident,
                &input.generics,
                enum_data,
            )?)),
            Data::Union(union_data) => error(
                union_data.union_token.span(),
                "expected one of: `struct`, `enum`",
            ),
        }
    }
}

impl StructInfo {
    fn parse_struct(ident: &Ident, generics: &Generics, data: &DataStruct) -> Result<Self> {
        let ident = ident.clone();
        let fields = data
            .fields
            .iter()
            .map(FieldInfo::parse_field)
            .collect::<Result<Vec<FieldInfo>>>()?;

        let generics = generics
            .params
            .iter()
            .map(|generic| match generic {
                GenericParam::Type(generic) => Ok(generic.ident.clone()),
                _ => error(generic.span(), "invalid generic type"),
            })
            .collect::<Result<Vec<Ident>>>()?;

        Ok(StructInfo {
            ident,
            fields,
            generics,
        })
    }
}

impl EnumInfo {
    fn parse_enum(ident: &Ident, generics: &Generics, data: &DataEnum) -> Result<Self> {
        let ident = ident.clone();
        let mut fields = data
            .variants
            .iter()
            .map(FieldInfo::parse_variant)
            .collect::<Result<Vec<FieldInfo>>>()?;

        let is_union = fields
            .iter()
            .any(|f| !matches!(f.field_type, FieldType::EnumVariant));
        if is_union {
            for field in &mut fields {
                if matches!(field.field_type, FieldType::EnumVariant) {
                    field.field_type = FieldType::Void();
                    field.is_unit_variant = true;
                }
            }
        }

        let generics = generics
            .params
            .iter()
            .map(|generic| match generic {
                GenericParam::Type(generic) => Ok(generic.ident.clone()),
                _ => error(generic.span(), "invalid generic type"),
            })
            .collect::<Result<Vec<Ident>>>()?;

        Ok(EnumInfo {
            ident,
            fields,
            generics,
        })
    }
}

impl FieldInfo {
    fn parse_field(field: &Field) -> Result<Self> {
        let attr_info = FieldAttributesInfo::new(&field.attrs)?;
        let (field_type, field_wrapper) = FieldType::parse(
            &field.ty,
            attr_info.adapter.as_ref(),
            attr_info.type_specifier,
        )?;

        if let FieldType::Phantom = field_type {
            if attr_info.skip
                || attr_info.skip_read
                || attr_info.skip_write
                || attr_info.union_field
                || attr_info.default.is_some()
                || attr_info.name_override.is_some()
                || attr_info.adapter.is_some()
                || !matches!(
                    attr_info.type_specifier,
                    FieldAttributeTypeSpecifier::Default
                )
            {
                return error(
                    field.ty.span(),
                    "PhantomData fields cannot have field attributes",
                );
            }
        }

        let (is_union_field, is_optional, box_kind) = match field_wrapper {
            FieldWrapper::Box(box_ident) if attr_info.union_field => {
                return error(box_ident.span(), "`Box<T>` types cannot be `union_field`s")
            }
            FieldWrapper::Arc(arc_ident) if attr_info.union_field => {
                return error(arc_ident.span(), "`Arc<T>` types cannot be `union_field`s")
            }
            FieldWrapper::None if attr_info.union_field => {
                return error(field.ty.span(), "`union_field`s must be `Option<T>`")
            }
            FieldWrapper::Option(_) if attr_info.union_field => (true, false, None),
            FieldWrapper::Option(_) => (false, true, None),
            FieldWrapper::Box(_) => (false, false, Some(BoxKind::Box)),
            FieldWrapper::Arc(_) => (false, false, Some(BoxKind::Arc)),
            FieldWrapper::None => (false, false, None),
        };

        let (skip_read, skip_write) = if attr_info.skip {
            (true, true)
        } else {
            (attr_info.skip_read, attr_info.skip_write)
        };

        match field_type {
            FieldType::UnnamedUnion(union_path) if is_union_field => {
                return error(union_path.span(), "unions cannot contain unnamed unions")
            }
            FieldType::GroupOrUnion(path) if is_optional => {
                return error(path.span(), "Groups and unions cannot be optional")
            }
            FieldType::UnnamedUnion(path) if is_optional => {
                return error(path.span(), "Groups and unions cannot be optional")
            }
            _ => {}
        }

        Ok(FieldInfo {
            rust_name: field.ident.as_ref().unwrap().clone(),
            field_type,
            capnp_name_override: attr_info.name_override,
            has_phantom_in_variant: false,
            is_unit_variant: false,
            is_union_field,
            is_optional,
            box_kind,
            skip_read,
            skip_write,
            default_override: attr_info.default,
        })
    }
    fn parse_variant(variant: &Variant) -> Result<Self> {
        let (variant_type, is_phantom) = get_variant_type(&variant.fields)?;
        let attr_info = FieldAttributesInfo::new(&variant.attrs)?;
        let (field_type, field_wrapper) = match variant_type {
            Some(ty) => FieldType::parse(ty, attr_info.adapter.as_ref(), attr_info.type_specifier)?,
            None => (FieldType::EnumVariant, FieldWrapper::None),
        };

        match field_type {
            FieldType::Phantom => {
                return error(
                    variant_type.unwrap().span(),
                    "Enums may not have `PhantomData` in the first spot in their variants. \
                   Place them in the second slot.",
                )
            }
            FieldType::UnnamedUnion(_) => {
                return error(
                    variant_type.unwrap().span(),
                    "unions cannot contain unnamed unions.",
                )
            }
            _ => {}
        }

        if let FieldWrapper::Option(ident) = field_wrapper {
            return error(ident.span(), "Enums may not have `Option<T>`");
        }
        if attr_info.skip
            || attr_info.skip_read
            || attr_info.skip_write
            || attr_info.default.is_some()
            || attr_info.union_field
        {
            return error(
                variant.span(),
                "Enums variants cannot have `skip`, `default`, or `union_field` attributes.",
            );
        }

        if matches!(field_type, FieldType::EnumVariant) {
            if !matches!(
                attr_info.type_specifier,
                FieldAttributeTypeSpecifier::Default
            ) || matches!(attr_info.adapter, Some(AdapterSpec::As(_)))
            {
                return error(
                    variant.span(),
                    "Simple enums cannot have type specifier or `as` attributes",
                );
            }
            if matches!(attr_info.adapter, Some(AdapterSpec::Via(_))) {
                return error(variant.span(), "Simple enums cannot have `via` attributes");
            }
        }

        let box_kind = match field_wrapper {
            FieldWrapper::Box(_) => Some(BoxKind::Box),
            FieldWrapper::Arc(_) => Some(BoxKind::Arc),
            _ => None,
        };

        Ok(FieldInfo {
            rust_name: variant.ident.clone(),
            field_type,
            capnp_name_override: attr_info.name_override,
            has_phantom_in_variant: is_phantom,
            is_unit_variant: false,
            is_union_field: false,
            is_optional: false,
            box_kind,
            skip_read: false,
            skip_write: false,
            default_override: None,
        })
    }
}

impl FieldType {
    fn parse(
        ty: &Type,
        adapter: Option<&AdapterSpec>,
        specifier: FieldAttributeTypeSpecifier,
    ) -> Result<(Self, FieldWrapper)> {
        if let Some(adapter) = adapter {
            return FieldType::parse_as(ty, adapter.wire_type(), adapter);
        }
        match try_peel_type(ty) {
            Some((ident, sub_type)) => match ident.to_string().as_str() {
                "PhantomData" => Ok((FieldType::Phantom, FieldWrapper::None)),
                "Option" => Ok((
                    FieldType::parse_type(sub_type, specifier)?,
                    FieldWrapper::Option(ident.clone()),
                )),
                "Box" => Ok((
                    FieldType::parse_type(sub_type, specifier)?,
                    FieldWrapper::Box(ident.clone()),
                )),
                "Arc" => Ok((
                    FieldType::parse_type(sub_type, specifier)?,
                    FieldWrapper::Arc(ident.clone()),
                )),
                _ => Ok((FieldType::parse_type(ty, specifier)?, FieldWrapper::None)),
            },
            None => Ok((FieldType::parse_type(ty, specifier)?, FieldWrapper::None)),
        }
    }

    fn parse_as(
        rust_ty: &Type,
        wire_ty: &Type,
        adapter: &AdapterSpec,
    ) -> Result<(Self, FieldWrapper)> {
        if let Some((ident, _)) = try_peel_type(rust_ty) {
            if ident == "PhantomData" {
                return Ok((FieldType::Phantom, FieldWrapper::None));
            }
        }
        if let Some((wire_ident, wire_sub)) = try_peel_type(wire_ty) {
            match wire_ident.to_string().as_str() {
                "Option" | "Box" | "Arc" => {
                    if let Some((rust_ident, rust_sub)) = try_peel_type(rust_ty) {
                        if rust_ident == wire_ident {
                            let wrapper = match wire_ident.to_string().as_str() {
                                "Option" => FieldWrapper::Option(rust_ident.clone()),
                                "Box" => FieldWrapper::Box(rust_ident.clone()),
                                "Arc" => FieldWrapper::Arc(rust_ident.clone()),
                                _ => unreachable!(),
                            };
                            return Ok((
                                FieldType::parse_type_as(rust_sub, wire_sub, adapter)?,
                                wrapper,
                            ));
                        }
                    }
                    let attr_name = adapter.attr_name();
                    return error(
                        wire_ident.span(),
                        format!(
                            "`{attr_name}` wrapper `{wire_ident}<...>` requires field type `{wire_ident}<...>`"
                        ),
                    );
                }
                _ => {}
            }
        }
        Ok((
            FieldType::parse_type_as(rust_ty, wire_ty, adapter)?,
            FieldWrapper::None,
        ))
    }

    fn parse_type_as(rust_ty: &Type, wire_ty: &Type, adapter: &AdapterSpec) -> Result<Self> {
        if let Some((wire_ident, wire_sub)) = try_peel_type(wire_ty) {
            match wire_ident.to_string().as_str() {
                "Option" | "Box" | "Arc" | "PhantomData" => {
                    return error(wire_ident.span(), "invalid generic argument type");
                }
                "Vec" => {
                    if let Some((rust_ident, rust_sub)) = try_peel_type(rust_ty) {
                        if rust_ident == "Vec" {
                            return Ok(FieldType::List(Box::new(FieldType::parse_type_as(
                                rust_sub, wire_sub, adapter,
                            )?)));
                        }
                    }
                    let attr_name = adapter.attr_name();
                    return error(
                        wire_ident.span(),
                        format!("`{attr_name}` wrapper `Vec<...>` requires field type `Vec<...>`"),
                    );
                }
                _ => {}
            }
        }
        Ok(FieldType::As {
            adapter: Box::new(adapter.wrap_leaf(wire_ty)),
            target: Box::new(rust_ty.clone()),
        })
    }
    fn parse_type(ty: &Type, specifier: FieldAttributeTypeSpecifier) -> Result<Self> {
        match ty {
            Type::Tuple(tuple) if tuple.elems.is_empty() => Ok(FieldType::Void()),
            Type::Path(path) => {
                let path = &path.path;
                let last_segment = path.segments.last().unwrap();
                let ident = &last_segment.ident;

                if matches!(
                    ident.to_string().as_str(),
                    "Option" | "Box" | "Arc" | "PhantomData"
                ) {
                    // These are taken care of in before this
                    error(ident.span(), "invalid generic argument type")
                } else if is_capnp_primative(path) {
                    Ok(FieldType::Primitive(path.clone()))
                } else if *ident == "String" {
                    Ok(FieldType::Text(path.clone()))
                } else if matches!(specifier, FieldAttributeTypeSpecifier::Data)
                    && is_capnp_data_type(path)
                {
                    Ok(FieldType::Data(path.clone()))
                } else {
                    match &last_segment.arguments {
                        PathArguments::None => match specifier {
                            FieldAttributeTypeSpecifier::Default => {
                                Ok(FieldType::Struct(path.clone()))
                            }
                            FieldAttributeTypeSpecifier::EnumRemote => {
                                Ok(FieldType::EnumRemote(path.clone()))
                            }
                            FieldAttributeTypeSpecifier::Enum => Ok(FieldType::Enum(path.clone())),
                            FieldAttributeTypeSpecifier::GroupOrUnion => {
                                Ok(FieldType::GroupOrUnion(path.clone()))
                            }
                            FieldAttributeTypeSpecifier::UnnamedUnion => {
                                Ok(FieldType::UnnamedUnion(path.clone()))
                            }
                            FieldAttributeTypeSpecifier::Data => error(
                                ident.span(),
                                "fields with `data` attribute must be of type `Vec<u8>`",
                            ),
                        },
                        PathArguments::AngleBracketed(args) if ident == "Vec" => {
                            match args.args.len() {
                                1 => {
                                    let arg = args.args.first().unwrap();
                                    match arg {
                                        GenericArgument::Type(ty) => Ok(FieldType::List(Box::new(
                                            FieldType::parse_type(ty, specifier)?,
                                        ))),
                                        _ => error(arg.span(), "invalid generic argument type"),
                                    }
                                }
                                _ => error(args.span(), "`Vec` fields must have only one argument"),
                            }
                        }
                        PathArguments::AngleBracketed(args) => match specifier {
                            FieldAttributeTypeSpecifier::Default => {
                                Ok(FieldType::GenericStruct(path.clone()))
                            }
                            FieldAttributeTypeSpecifier::GroupOrUnion => {
                                Ok(FieldType::GroupOrUnion(path.clone()))
                            }
                            FieldAttributeTypeSpecifier::UnnamedUnion => {
                                Ok(FieldType::UnnamedUnion(path.clone()))
                            }
                            _ => error(
                                args.span(),
                                "generic arguments can not be specified in unions",
                            ),
                        },
                        PathArguments::Parenthesized(args) => {
                            error(args.span(), "invalid generic argument types")
                        }
                    }
                }
            }
            _ => error(ty.span(), "incompatible field type"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum FieldAttributeTypeSpecifier {
    Default,
    EnumRemote,
    Enum,
    GroupOrUnion,
    UnnamedUnion,
    Data,
}

enum AdapterSpec {
    As(Type),
    Via(Type),
}

impl AdapterSpec {
    fn attr_name(&self) -> &'static str {
        match self {
            AdapterSpec::As(_) => "as",
            AdapterSpec::Via(_) => "via",
        }
    }

    fn wire_type(&self) -> &Type {
        match self {
            AdapterSpec::As(ty) | AdapterSpec::Via(ty) => ty,
        }
    }

    fn wrap_leaf(&self, wire_ty: &Type) -> Type {
        match self {
            AdapterSpec::As(_) => wire_ty.clone(),
            AdapterSpec::Via(_) => syn::parse_quote!(::capnp_conv2::Via<#wire_ty>),
        }
    }
}

struct FieldAttributesInfo {
    pub name_override: Option<Ident>,
    pub type_specifier: FieldAttributeTypeSpecifier,
    pub adapter: Option<AdapterSpec>,
    pub default: Option<Path>,
    pub skip: bool,
    pub skip_read: bool,
    pub skip_write: bool,
    pub union_field: bool,
}

impl FieldAttributesInfo {
    #[allow(clippy::too_many_lines)]
    pub fn new(attributes: &[Attribute]) -> Result<Self> {
        let mut attr_info = Self {
            name_override: None,
            type_specifier: FieldAttributeTypeSpecifier::Default,
            adapter: None,
            default: None,
            skip: false,
            skip_read: false,
            skip_write: false,
            union_field: false,
        };

        let mut processed_attrs = HashMap::new();
        for attr in attributes {
            if !is_capnp_attr(attr) {
                continue;
            }

            attr.parse_nested_meta(|meta| {
                let attr = if meta.path.is_ident("name") {
                    let lit_str = meta.value()?.parse::<LitStr>()?;
                    let name = lit_str.parse_with(Ident::parse_any)?;

                    attr_info.name_override = Some(name.clone());
                    FieldAttribute::Name(meta.path.clone())
                } else if meta.path.is_ident("type") {
                    let lit_str = meta.value()?.parse::<LitStr>()?.value();

                    match lit_str.as_str() {
            "enum" => {
              attr_info.type_specifier = FieldAttributeTypeSpecifier::Enum;
              FieldAttribute::Type(meta.path.clone())
            }
            "enum_remote" => {
              attr_info.type_specifier = FieldAttributeTypeSpecifier::EnumRemote;
              FieldAttribute::Type(meta.path.clone())
            }
            "group" => {
              attr_info.type_specifier = FieldAttributeTypeSpecifier::GroupOrUnion;
              FieldAttribute::Type(meta.path.clone())
            }
            "union" => {
              attr_info.type_specifier = FieldAttributeTypeSpecifier::GroupOrUnion;
              FieldAttribute::Type(meta.path.clone())
            }
            "unnamed_union" => {
              attr_info.type_specifier = FieldAttributeTypeSpecifier::UnnamedUnion;
              FieldAttribute::Type(meta.path.clone())
            }
            "data" => {
              attr_info.type_specifier = FieldAttributeTypeSpecifier::Data;
              FieldAttribute::Type(meta.path.clone())
            }
            _ => {
              return Err(meta.error(
                "expected `enum`, `enum_remote`, `group`, `union`, `unnamed_union`, or `data`",
              ))
            }
          }
                } else if meta.path.is_ident("as") {
                    let ty = meta.value()?.parse::<LitStr>()?.parse::<Type>()?;
                    attr_info.adapter = Some(AdapterSpec::As(ty));
                    FieldAttribute::As(meta.path.clone())
                } else if meta.path.is_ident("via") {
                    let ty = meta.value()?.parse::<LitStr>()?.parse::<Type>()?;
                    attr_info.adapter = Some(AdapterSpec::Via(ty));
                    FieldAttribute::Via(meta.path.clone())
                } else if meta.path.is_ident("default") {
                    let path = meta.value()?.parse::<LitStr>()?.parse::<Path>()?;

                    if path == as_turbofish(&path) {
                        attr_info.default = Some(path.clone());
                        FieldAttribute::Default(meta.path.clone())
                    } else {
                        return Err(meta.error("not in turbofish format"));
                    }
                } else if meta.path.is_ident("skip") {
                    attr_info.skip = true;
                    FieldAttribute::Skip(meta.path.clone())
                } else if meta.path.is_ident("skip_read") {
                    attr_info.skip_read = true;
                    FieldAttribute::SkipRead(meta.path.clone())
                } else if meta.path.is_ident("skip_write") {
                    attr_info.skip_write = true;
                    FieldAttribute::SkipWrite(meta.path.clone())
                } else if meta.path.is_ident("union_variant") {
                    attr_info.union_field = true;
                    FieldAttribute::UnionField(meta.path.clone())
                } else {
                    return Err(meta.error(
                        "expected `name`, `type`, `as`, `via`, `skip`, `skip_read`, \
                `skip_write`, `default`, or `union_variant`",
                    ));
                };

                let discriminant = discriminant(&attr);

                if let hash_map::Entry::Vacant(e) = processed_attrs.entry(discriminant) {
                    e.insert(attr);

                    Ok(())
                } else {
                    Err(meta.error("duplicate attribute"))
                }
            })?;
        }

        // Validate
        for attr in processed_attrs.values() {
            match attr {
                FieldAttribute::Default(ident)
                    if !processed_attrs.values().any(|a| {
                        matches!(a, FieldAttribute::Skip(_) | FieldAttribute::SkipRead(_))
                    }) =>
                {
                    return error(
                        ident.span(),
                        "`default` attribute with no `skip` or `skip_read` will never be used",
                    )
                }
                FieldAttribute::Skip(ident)
                    if processed_attrs.values().any(|a| {
                        matches!(
                            a,
                            FieldAttribute::SkipRead(_) | FieldAttribute::SkipWrite(_)
                        )
                    }) =>
                {
                    return error(
                        ident.span(),
                        "`skip` specified in additon to `skip_read` and/or `skip_write`",
                    )
                }
                FieldAttribute::As(ident)
                    if processed_attrs
                        .values()
                        .any(|a| matches!(a, FieldAttribute::Type(_))) =>
                {
                    return error(ident.span(), "`as` cannot be combined with `type`")
                }
                FieldAttribute::As(ident)
                    if processed_attrs
                        .values()
                        .any(|a| matches!(a, FieldAttribute::Skip(_))) =>
                {
                    return error(
                        ident.span(),
                        "`as` attribute with `skip` will never be used",
                    )
                }
                FieldAttribute::Via(ident)
                    if processed_attrs
                        .values()
                        .any(|a| matches!(a, FieldAttribute::As(_))) =>
                {
                    return error(ident.span(), "`via` cannot be combined with `as`")
                }
                FieldAttribute::Via(ident)
                    if processed_attrs
                        .values()
                        .any(|a| matches!(a, FieldAttribute::Type(_))) =>
                {
                    return error(ident.span(), "`via` cannot be combined with `type`")
                }
                FieldAttribute::Via(ident)
                    if processed_attrs
                        .values()
                        .any(|a| matches!(a, FieldAttribute::Skip(_))) =>
                {
                    return error(
                        ident.span(),
                        "`via` attribute with `skip` will never be used",
                    )
                }
                _ => {}
            }
        }

        Ok(attr_info)
    }
}

#[derive(Debug, Clone)]
enum FieldAttribute {
    Name(Path),
    Type(Path),
    As(Path),
    Via(Path),
    Default(Path),
    Skip(Path),
    SkipRead(Path),
    SkipWrite(Path),
    UnionField(Path),
}

impl ToTokens for FieldAttribute {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        match self {
            FieldAttribute::Name(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::Type(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::As(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::Via(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::Default(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::Skip(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::SkipRead(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::SkipWrite(a) => tokens.extend(a.into_token_stream()),
            FieldAttribute::UnionField(a) => tokens.extend(a.into_token_stream()),
        }
    }
}

fn is_capnp_primative(path: &Path) -> bool {
    matches!(
        path.segments.last().unwrap().ident.to_string().as_str(),
        "bool" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32" | "u64" | "f32" | "f64"
    )
}

/// Returns if the type signature is `Vec<u8>`, which corresponds to capnp's `Data`
fn is_capnp_data_type(path: &Path) -> bool {
    if path.segments.last().unwrap().ident == "Vec" {
        if let PathArguments::AngleBracketed(args) = &path.segments.last().unwrap().arguments {
            if args.args.len() == 1 {
                if let GenericArgument::Type(Type::Path(path)) = args.args.first().unwrap() {
                    return path.path.segments.last().unwrap().ident == "u8";
                }
            }
        }
    }
    false
}

//returns the type of the variant's first slot, and true if the second slot contains PhntomData
fn get_variant_type(fields: &Fields) -> Result<(Option<&Type>, bool)> {
    match fields {
        Fields::Unit => Ok((None, false)),
        Fields::Unnamed(fields) => match fields.unnamed.len() {
            1 => Ok((Some(&fields.unnamed.first().unwrap().ty), false)),
            2 => {
                let second_field_type = &fields.unnamed[1].ty;
                match second_field_type {
                    Type::Path(path)
                        if path
                            .path
                            .segments
                            .last()
                            .unwrap()
                            .ident
                            .to_string()
                            .as_str()
                            == "PhantomData" => {}
                    _ => {
                        return error(
                            second_field_type.span(),
                            "second type of an enum can only be `PhantomData<T>`",
                        )
                    }
                }
                Ok((Some(&fields.unnamed.first().unwrap().ty), true))
            }
            _ => error(
                fields.span(),
                "enum variants may only contain 1 field (plus an optional `PhantomData`",
            ),
        },
        Fields::Named(_) => unimplemented!(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_item(src: &str) -> Result<ItemInfo> {
        let input: DeriveInput = syn::parse_str(src).unwrap();
        ItemInfo::parse_input(&input)
    }

    #[test]
    fn rejects_as_with_type() {
        let err = parse_item(
            r#"
            struct S {
                #[capnp_conv(as = "OptString", type = "data")]
                f: Vec<u8>,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("`as` cannot be combined with `type`"));
    }

    #[test]
    fn rejects_as_with_skip() {
        let err = parse_item(
            r#"
            struct S {
                #[capnp_conv(as = "OptString", skip)]
                f: Option<String>,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("`as` attribute with `skip` will never be used"));
    }

    #[test]
    fn rejects_as_on_phantom_data() {
        let err = parse_item(
            r#"
            struct S<T> {
                #[capnp_conv(as = "OptString")]
                p: PhantomData<T>,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("PhantomData fields cannot have field attributes"));
    }

    #[test]
    fn rejects_as_on_simple_enum_variant() {
        let err = parse_item(
            r#"
            enum E {
                #[capnp_conv(as = "OptString")]
                A,
                B,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("Simple enums cannot have type specifier or `as` attributes"));
    }

    #[test]
    fn rejects_mismatched_as_wrappers() {
        for (src, expected) in [
            (
                r#"struct S { #[capnp_conv(as = "Option<IpV4>")] f: Ipv4Addr }"#,
                "`as` wrapper `Option<...>` requires field type `Option<...>`",
            ),
            (
                r#"struct S { #[capnp_conv(as = "Box<IpV4>")] f: Ipv4Addr }"#,
                "`as` wrapper `Box<...>` requires field type `Box<...>`",
            ),
            (
                r#"struct S { #[capnp_conv(as = "Vec<IpV4>")] f: Ipv4Addr }"#,
                "`as` wrapper `Vec<...>` requires field type `Vec<...>`",
            ),
            (
                r#"struct S { #[capnp_conv(as = "Vec<Option<IpV4>>")] f: Vec<Option<Ipv4Addr>> }"#,
                "invalid generic argument type",
            ),
            (
                r#"enum E { #[capnp_conv(as = "Option<IpV4>")] A(Option<Ipv4Addr>), B(()) }"#,
                "Enums may not have `Option<T>`",
            ),
        ] {
            let err = parse_item(src).unwrap_err();
            assert!(
                err.to_string().contains(expected),
                "for `{src}`, expected `{expected}`, got `{err}`"
            );
        }
    }

    #[test]
    fn rejects_via_with_as() {
        let err = parse_item(
            r#"
            struct S {
                #[capnp_conv(as = "IpV4", via = "IpV4")]
                f: Ipv4Addr,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("`via` cannot be combined with `as`"));
    }

    #[test]
    fn rejects_via_with_type() {
        let err = parse_item(
            r#"
            struct S {
                #[capnp_conv(via = "IpV4", type = "data")]
                f: Vec<u8>,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("`via` cannot be combined with `type`"));
    }

    #[test]
    fn rejects_via_with_skip() {
        let err = parse_item(
            r#"
            struct S {
                #[capnp_conv(via = "IpV4", skip)]
                f: Ipv4Addr,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("`via` attribute with `skip` will never be used"));
    }

    #[test]
    fn rejects_via_on_phantom_data() {
        let err = parse_item(
            r#"
            struct S<T> {
                #[capnp_conv(via = "IpV4")]
                p: PhantomData<T>,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("PhantomData fields cannot have field attributes"));
    }

    #[test]
    fn rejects_via_on_simple_enum_variant() {
        let err = parse_item(
            r#"
            enum E {
                #[capnp_conv(via = "IpV4")]
                A,
                B,
            }
            "#,
        )
        .unwrap_err();
        assert!(err
            .to_string()
            .contains("Simple enums cannot have `via` attributes"));
    }

    #[test]
    fn rejects_mismatched_via_wrappers() {
        for (src, expected) in [
            (
                r#"struct S { #[capnp_conv(via = "Option<IpV4>")] f: Ipv4Addr }"#,
                "`via` wrapper `Option<...>` requires field type `Option<...>`",
            ),
            (
                r#"struct S { #[capnp_conv(via = "Box<IpV4>")] f: Ipv4Addr }"#,
                "`via` wrapper `Box<...>` requires field type `Box<...>`",
            ),
            (
                r#"struct S { #[capnp_conv(via = "Vec<IpV4>")] f: Ipv4Addr }"#,
                "`via` wrapper `Vec<...>` requires field type `Vec<...>`",
            ),
            (
                r#"struct S { #[capnp_conv(via = "Vec<Option<IpV4>>")] f: Vec<Option<Ipv4Addr>> }"#,
                "invalid generic argument type",
            ),
            (
                r#"enum E { #[capnp_conv(via = "Option<IpV4>")] A(Option<Ipv4Addr>), B(()) }"#,
                "Enums may not have `Option<T>`",
            ),
        ] {
            let err = parse_item(src).unwrap_err();
            assert!(
                err.to_string().contains(expected),
                "for `{src}`, expected `{expected}`, got `{err}`"
            );
        }
    }
}
