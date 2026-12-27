use duplex_protocol::{Definition, Role};
use typedef_schema::{SchemaLibrary, Version};

use crate::Module;

#[test]
fn should_generate_cs_modules_for_both_roles_on_valid_protocol() {
    let source = r#"use core 1.0;
protocol Echo = "echo" {
    provider Server { message Ask { value: u32 } -> u32 }
    client Caller { message Notice { text: string } }
}"#;
    let mut library = SchemaLibrary::new(Vec::new());
    let history = library
        .build_versions::<Definition>("echo_cs_unit", &[(Version::new(1, 0), source)])
        .expect("history builds");
    let major = history.find_major(1).expect("major 1 exists");

    let provider = Module::generate(major, Role::Provider, "Acme.Echo", "unit test")
        .expect("provider module generates")
        .to_string();

    assert!(provider.contains("namespace Acme.Echo.Provider;"));
    assert!(
        provider.contains(
            "public sealed class ServerChannel : global::Typeport.Duplex.ProviderChannel"
        )
    );
    assert!(provider.contains("public sealed class Ask : global::Typeport.Duplex.Message"));
    assert!(!provider.contains("class CallerChannel"));

    let client = Module::generate(major, Role::Client, "Acme.Echo", "unit test")
        .expect("client module generates")
        .to_string();

    assert!(client.contains("namespace Acme.Echo.Client;"));
    assert!(
        client
            .contains("public sealed class CallerChannel : global::Typeport.Duplex.ClientChannel")
    );
    assert!(client.contains("public sealed class Ask : global::Typeport.Duplex.Message"));
    assert!(!client.contains("class ServerChannel"));
}

#[test]
fn should_reject_open_operations_name_only_when_handshake_open_member_is_emitted() {
    let without_open = r#"use core 1.0;
protocol PingOnly = "ping" {
    provider Server { message OpenOperations {} }
    client Caller { message Notice {} }
}"#;
    let with_open = r#"use core 1.0;
struct Creds { token: string }
protocol PingOpen = "ping-open" {
    open Creds;
    provider Server { message OpenOperations {} }
    client Caller { message Notice {} }
}"#;

    let mut lib_a = SchemaLibrary::new(Vec::new());
    let history_a = lib_a
        .build_versions::<Definition>("cs_no_open", &[(Version::new(1, 0), without_open)])
        .expect("history a builds");
    let allowed = Module::generate(
        history_a.find_major(1).unwrap(),
        Role::Provider,
        "Acme.A",
        "unit test",
    );

    assert!(allowed.is_ok(), "unemitted member name is allowed");

    let mut lib_b = SchemaLibrary::new(Vec::new());
    let history_b = lib_b
        .build_versions::<Definition>("cs_with_open", &[(Version::new(1, 0), with_open)])
        .expect("history b builds");
    let error = Module::generate(
        history_b.find_major(1).unwrap(),
        Role::Provider,
        "Acme.B",
        "unit test",
    )
    .err()
    .expect("OpenOperations collides with emitted handshake member");

    assert!(error.contains("OpenOperations"));
    assert!(error.contains("conflicts with a generated protocol member"));
}

#[test]
fn should_reject_protocol_name_colliding_with_generated_binding_member() {
    let source = r#"use core 1.0;
protocol Binding = "binding" {
    provider Server { message Ping {} }
    client Caller { message Notice {} }
}"#;
    let mut library = SchemaLibrary::new(Vec::new());
    let history = library
        .build_versions::<Definition>("cs_binding_collision", &[(Version::new(1, 0), source)])
        .expect("history builds");

    let error = Module::generate(
        history.find_major(1).unwrap(),
        Role::Provider,
        "Acme.Collision",
        "unit test",
    )
    .err()
    .expect("Binding protocol name collides");

    assert!(error.contains("`Binding` conflicts with a generated protocol member"));
}
