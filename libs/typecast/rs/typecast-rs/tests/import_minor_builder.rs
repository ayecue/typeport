use std::panic::{AssertUnwindSafe, catch_unwind};

use quote::quote;
use typecast_rs::RustImportMinorBuilder;
use typedef_rs::RuntimeImportTable;
use typedef_schema::Version;
use typedef_test_support::{PanicMessage, SchemaFixture, TempRoot};

use crate::support::import_minor_builder::Settings;

#[test]
fn should_leave_types_without_shifted_import_minors_untouched_and_without_runtime_imports() {
    let versions = Settings::build(&[
        (
            Version::new(1, 0),
            "use level 1.0;\nstruct S { limit: Limit }",
        ),
        (
            Version::new(1, 1),
            "use level 1.1;\nstruct S { limit: Limit }",
        ),
    ]);
    let version = versions.latest().expect("a latest version");
    let runtime = RuntimeImportTable::new();
    let builder = RustImportMinorBuilder::new(&version.definition, &version.additions, &runtime);
    let field_ty = SchemaFixture::field_type(&version.definition, "S", "limit");
    let write = quote!(writer.write_limit(value););
    let read = quote!(reader.read_limit()?);

    assert_eq!(
        builder.generate_write(&field_ty, write.clone()).to_string(),
        write.to_string()
    );
    assert_eq!(
        builder.generate_read(&field_ty, read.clone()).to_string(),
        read.to_string()
    );
    assert_eq!(runtime.generate_uses().to_string(), "");
}

#[test]
fn should_wrap_shifted_imported_types_in_import_minor_scopes_for_write_and_read() {
    let versions = Settings::build_with_minor_shift();
    let version = versions.latest().expect("a latest version");
    let runtime = RuntimeImportTable::new();
    let builder = RustImportMinorBuilder::new(&version.definition, &version.additions, &runtime);

    let limit_ty = SchemaFixture::field_type(&version.definition, "S", "limit");
    let items_ty = SchemaFixture::field_type(&version.definition, "S", "items");
    let write = quote!(writer.write_limit(value););
    let read = quote!(reader.read_limit()?);

    let expected_write = quote! {
        writer.write_at_minor(ImportMinorMapping(&[0, 0, 1]).resolve(writer.minor()), |writer| {
            writer.write_limit(value);
            Ok(())
        })?;
    };
    let expected_read = quote! {
        reader.read_at_minor(ImportMinorMapping(&[0, 0, 1]).resolve(reader.minor()), |reader| {
            let value = reader.read_limit()?;
            Ok(value)
        })?
    };

    assert_eq!(
        builder.generate_write(&limit_ty, write.clone()).to_string(),
        expected_write.to_string()
    );
    assert_eq!(
        builder.generate_read(&limit_ty, read.clone()).to_string(),
        expected_read.to_string()
    );

    let list_read = quote!(reader.read_limits()?);
    let expected_list_read = quote! {
        reader.read_at_minor(ImportMinorMapping(&[0, 0, 1]).resolve(reader.minor()), |reader| {
            let value = reader.read_limits()?;
            Ok(value)
        })?
    };

    assert_eq!(
        builder.generate_read(&items_ty, list_read).to_string(),
        expected_list_read.to_string()
    );
    assert_eq!(
        runtime.generate_uses().to_string(),
        quote!(
            use typecast_core::ImportMinorMapping;
        )
        .to_string()
    );
}

#[test]
fn should_not_wrap_local_types_even_when_the_schema_has_shifted_imports() {
    let versions = Settings::build_with_minor_shift();
    let version = versions.latest().expect("a latest version");
    let runtime = RuntimeImportTable::new();
    let builder = RustImportMinorBuilder::new(&version.definition, &version.additions, &runtime);
    let local_ty = SchemaFixture::field_type(&version.definition, "S", "local");
    let scalar_ty = SchemaFixture::field_type(&version.definition, "S", "count");

    let local_write = quote!(self.write_local(););

    assert_eq!(
        builder
            .generate_write(&local_ty, local_write.clone())
            .to_string(),
        local_write.to_string()
    );
    assert_eq!(
        builder
            .generate_write(&scalar_ty, quote!(writer.write_u32(v)))
            .to_string(),
        quote!(writer.write_u32(v)).to_string()
    );
    assert_eq!(runtime.generate_uses().to_string(), "");
}

#[test]
fn should_use_full_runtime_paths_when_import_minor_mapping_is_shadowed() {
    let versions = Settings::build_with_minor_shift();
    let version = versions.latest().expect("a latest version");
    let runtime = RuntimeImportTable::new().with_root("typecast_core", quote!(renamed_typecast));

    runtime.declare_names([String::from("ImportMinorMapping"), String::from("Ok")]);

    let builder = RustImportMinorBuilder::new(&version.definition, &version.additions, &runtime);
    let limit_ty = SchemaFixture::field_type(&version.definition, "S", "limit");

    let actual = builder.generate_write(&limit_ty, quote!(writer.write_limit(value);));

    let expected = quote! {
        writer.write_at_minor(renamed_typecast::ImportMinorMapping(&[0, 0, 1]).resolve(writer.minor()), |writer| {
            writer.write_limit(value);
            std::result::Result::Ok(())
        })?;
    };

    assert_eq!(actual.to_string(), expected.to_string());
    assert_eq!(runtime.generate_uses().to_string(), "");
}

#[test]
fn should_panic_when_a_container_mixes_two_schemas_with_shifted_import_minors() {
    let root = TempRoot::new(env!("CARGO_TARGET_TMPDIR"));

    root.record_schema(
        "alpha",
        &[
            ("1.0", "enum Key { A }\nstruct Item { a: u8 }"),
            ("1.1", "enum Key { A, B }\nstruct Item { a: u8 }"),
        ],
    );
    root.record_schema(
        "beta",
        &[
            ("1.0", "struct Item { a: u8 }"),
            ("1.1", "struct Item { a: u8, b: u8 = 1 }"),
        ],
    );

    let versions = root
        .library()
        .build_versions::<typedef_schema::Schema>(
            "combined",
            &[
                (
                    Version::new(1, 0),
                    "use alpha 1.0 as a;\nuse beta 1.0 as b;\nstruct C { pair: record<a.Key, b.Item> }",
                ),
                (
                    Version::new(1, 1),
                    "use alpha 1.0 as a;\nuse beta 1.0 as b;\nstruct C { pair: record<a.Key, b.Item> }",
                ),
                (
                    Version::new(1, 2),
                    "use alpha 1.1 as a;\nuse beta 1.1 as b;\nstruct C { pair: record<a.Key, b.Item> }",
                ),
            ],
        )
        .expect("the combined versions build");
    let version = versions.latest().expect("a latest version");
    let runtime = RuntimeImportTable::new();
    let builder = RustImportMinorBuilder::new(&version.definition, &version.additions, &runtime);
    let pair_ty = SchemaFixture::field_type(&version.definition, "C", "pair");

    let write_panic = catch_unwind(AssertUnwindSafe(|| {
        builder.generate_write(&pair_ty, quote!(writer.write_pair(value)))
    }))
    .expect_err("mixing shifted schemas panics on write");
    let read_panic = catch_unwind(AssertUnwindSafe(|| {
        builder.generate_read(&pair_ty, quote!(reader.read_pair()?))
    }))
    .expect_err("mixing shifted schemas panics on read");

    let expected = "a type refers to types of the schemas `alpha` and `beta`, which the definition imports at minors that differ from its own; declare a struct for each schema";

    assert_eq!(PanicMessage::text(write_panic.as_ref()), expected);
    assert_eq!(PanicMessage::text(read_panic.as_ref()), expected);
}
