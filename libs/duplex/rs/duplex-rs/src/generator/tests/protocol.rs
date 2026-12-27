use duplex_protocol::Role;
use quote::ToTokens;
use syn::{ImplItem, Item};
use typedef_schema::Version;

use crate::generator::test_support::{FixtureSupport, PROTOCOL_SOURCES};
use crate::{BindingError, Generator};

#[test]
fn should_generate_parseable_client_and_provider_modules_with_role_markers() {
    let imports = FixtureSupport::empty_imports();
    let history = FixtureSupport::from_sources("echo", &[(Version::new(1, 0), PROTOCOL_SOURCES)]);
    let major = history.find_major(1).expect("major 1 exists");

    let client_tokens = Generator::new(major, &imports)
        .generate_protocol(Role::Client)
        .expect("client bindings generate");

    let client = FixtureSupport::assert_valid_rust(client_tokens.clone());

    let client_text = FixtureSupport::compact(&client_tokens);

    assert!(client_text.contains("duplex_client::GENERATED_CODE_1_0"));
    assert!(!client_text.contains("duplex_provider::GENERATED_CODE_1_0"));
    for peer in ["Responder", "Caller"] {
        assert!(client.items.iter().any(|item| matches!(
            item, Item::Struct(declaration) if declaration.ident == peer
        )));
    }

    let provider_tokens = Generator::new(major, &imports)
        .generate_protocol(Role::Provider)
        .expect("provider bindings generate");

    FixtureSupport::assert_valid_rust(provider_tokens.clone());

    let provider_text = FixtureSupport::compact(&provider_tokens);

    assert!(provider_text.contains("duplex_provider::GENERATED_CODE_1_0"));
    assert!(!provider_text.contains("duplex_client::GENERATED_CODE_1_0"));
}

#[test]
fn should_apply_custom_runtime_paths_on_selected_roots() {
    let imports = FixtureSupport::empty_imports();
    let history = FixtureSupport::from_sources("echo", &[(Version::new(1, 0), PROTOCOL_SOURCES)]);
    let major = history.find_major(1).expect("major 1 exists");
    let core_path = FixtureSupport::path("custom_core");
    let transport_path = FixtureSupport::path("custom_transport");
    let channel_path = FixtureSupport::path("custom_channel");
    let client_path = FixtureSupport::path("custom_client");

    let tokens = Generator::new(major, &imports)
        .with_core(Some(&core_path))
        .with_transport(Some(&transport_path))
        .with_channel(Some(&channel_path))
        .with_client(Some(&client_path))
        .with_provider(None)
        .generate_protocol(Role::Client)
        .expect("client bindings generate with custom runtimes");

    FixtureSupport::assert_valid_rust(tokens.clone());

    let text = FixtureSupport::compact(&tokens);

    for runtime in ["core", "transport", "channel", "client"] {
        assert!(text.contains(&format!("custom_{runtime}::GENERATED_CODE_1_0")));
        assert!(!text.contains(&format!("duplex_{runtime}::")));
    }
}

#[test]
fn should_report_no_protocol_with_the_latest_minor_version() {
    let imports = FixtureSupport::empty_imports();
    let schema_source = "use core 1.0;\nstruct Shape { sides: u8 }";
    let history = FixtureSupport::from_sources(
        "shapes",
        &[
            (Version::new(1, 0), schema_source),
            (Version::new(1, 1), schema_source),
        ],
    );
    let major = history.find_major(1).expect("major 1 exists");

    let error = Generator::new(major, &imports)
        .generate_protocol(Role::Provider)
        .expect_err("a major without a protocol is rejected");

    assert_eq!(error, BindingError::NoProtocol(Version::new(1, 1)));
    assert_eq!(error.to_string(), "1.1 declares no protocol");
}

#[test]
fn should_generate_at_latest_selected_minor_and_supported_calculator_majors() {
    let imports = FixtureSupport::empty_imports();
    let history = FixtureSupport::from_sources(
        "echo_minors",
        &[
            (Version::new(1, 0), PROTOCOL_SOURCES),
            (Version::new(1, 1), PROTOCOL_SOURCES),
        ],
    );
    let major = history.find_major(1).expect("major 1 exists");
    let tokens = Generator::new(major, &imports)
        .generate_protocol(Role::Provider)
        .expect("latest minor bindings generate");

    let module = FixtureSupport::assert_valid_rust(tokens);
    let versions: Vec<_> = module
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Impl(block) => Some(&block.items),
            _ => None,
        })
        .flatten()
        .filter_map(|item| match item {
            ImplItem::Const(item) if item.ident == "VERSION" => {
                Some(FixtureSupport::compact(&item.expr.to_token_stream()))
            }
            _ => None,
        })
        .collect();

    assert_eq!(versions, ["Version{major:1,minor:1}"]);

    let calculator = FixtureSupport::repository_fixture("calculator");

    for (major_number, role) in [(1, Role::Provider), (1, Role::Client), (2, Role::Provider)] {
        let major = calculator.find_major(major_number).expect("major exists");
        let tokens = Generator::new(major, &imports)
            .generate_protocol(role)
            .expect("supported calculator bindings generate");

        FixtureSupport::assert_valid_rust(tokens);
    }
}
