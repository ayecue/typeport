use duplex_cs::{Module, Role};
use duplex_protocol::Definition;
use duplex_test_support::generation::DefinitionFixture;
use typedef_schema::{Version, VersionHistory};

#[test]
fn should_report_an_unmapped_direct_import_before_rendering() {
    let major = DefinitionFixture::load_major("hooks", 1);
    let error = Module::generate(major, Role::Provider, "Tests", "hooks")
        .err()
        .expect("an alias needs a namespace");

    assert_eq!(error, "missing C# namespace for import `releases`");
}

#[test]
fn should_generate_the_calculator() {
    let major = DefinitionFixture::load_major("calculator", 1);

    let module = Module::generate(
        major,
        Role::Provider,
        "Typeport.Duplex.TestSupport.Calculator",
        "calculator 1.1 for the provider (calculator)",
    )
    .unwrap()
    .to_string();

    assert!(
        module.contains(
            "public sealed class CalculatorChannel : global::Typeport.Duplex.ProviderChannel"
        ),
        "{module}"
    );
    assert!(module.contains("namespace Typeport.Duplex.TestSupport.Calculator.Provider;"));
    assert!(module.contains("GeneratedProviderCode_1_0"));
    assert!(
        module.contains("requiredCapabilities: global::Typeport.Duplex.Capabilities.Persistent")
    );
    assert!(module.contains("base(transport, Calculation.Binding,"));
    assert!(module.contains("MessageOperations<Add>("));
    assert!(module.contains("AddCodec.CreateOperations(Add.MessageType)"));
    assert!(module.contains("PayloadOperations<long>(ResponseEndPayload,"));
    assert!(module.contains("DivideCodec.FailureOperations"));
    assert!(!module.contains("createResult:"));
    assert!(!module.contains("write: (message, writer)"));
    assert!(module.contains("HandleAdd(Add message"));
    assert!(module.contains("Task<bool> ConfirmAsync(Confirm message"));
    assert!(!module.contains(" AddAsync("));

    let client = Module::generate(major, Role::Client, "Tests", "calculator 1.1")
        .unwrap()
        .to_string();

    assert!(client.contains("Task<long> AddAsync(Add message"));
    assert!(client.contains("CallResult<Quotient, DivisionFailure>> DivideAsync("));
    assert!(client.contains("IDownload<Phase, uint, ulong> Count("));
    assert!(client.contains("IUpload<long, global::Typeport.Duplex.Unit, long> Sum("));
    assert!(client.contains("HandleConfirm(Confirm message"));
    assert!(!client.contains(" ConfirmAsync("));
    assert!(client.contains("maxItems: 1000, itemSize: 10"));
    assert!(client.contains("timeout: 1000"));
    assert!(client.contains("writer.Minor >= 1"));
    assert!(client.contains("reader.Minor >= 1"));
}

#[test]
fn should_generate_health_check_overrides() {
    let source = r#"
        use core 1.0;
        protocol Service = "service" {
            flavour tcp { max_message = 1MiB; timeout = 30s; stream_window = 16; }
            flavour port { health_check = off; }
            flavour stdio { health_check = { interval = 1000, close_threshold = 7 }; }
            client User {}
            provider Server {}
        }
    "#;
    let versions =
        VersionHistory::<Definition>::from_sources("service", &[(Version::new(1, 0), source)])
            .expect("the definition loads");
    let module = Module::generate(
        versions.find_major(1).expect("major 1"),
        Role::Provider,
        "Tests",
        "service 1.0",
    )
    .unwrap()
    .to_string();

    assert!(module.contains("HealthCheck.Default.ApplyOverrides(1000, null, 7)"));
    assert!(module.contains("requiredCapabilities: global::Typeport.Duplex.Capabilities.None"));
    assert!(module.contains("timeout: 30000, streamWindow: 16"));
    assert!(
        module.contains(r#""port", healthCheck: null, maxMessage: null, withoutHealthCheck: true"#)
    );
    assert!(
        module.contains(
            r#""tcp", healthCheck: null, maxMessage: 1048576, withoutHealthCheck: false"#
        )
    );
}

#[test]
fn should_generate_peer_initiated_duplex_streams_with_declared_failures() {
    let source = r#"
        use core 1.0;
        protocol Transfer = "transfer" {
            client Receiver {
                message Copy {
                    items: Stream(_, u32)<u8>(1..=12),
                } -> Result<Stream(bool, _)<string>, Failure>
            }
            provider Sender {}
        }
        enum Failure { Missing }
    "#;
    let versions =
        VersionHistory::<Definition>::from_sources("transfer", &[(Version::new(1, 0), source)])
            .unwrap();
    let major = versions.find_major(1).unwrap();
    let client = Module::generate(major, Role::Client, "Tests", "transfer")
        .unwrap()
        .to_string();
    let provider = Module::generate(major, Role::Provider, "Tests", "transfer")
        .unwrap()
        .to_string();

    assert!(client.contains("IStreamReader<byte, uint> reader"));
    assert!(client.contains("IResponseWriter<bool, string> writer"));
    assert!(client.contains("CallResult<global::Typeport.Duplex.Unit, Failure>"));
    assert!(client.contains("minItems: 1, maxItems: 12"));
    assert!(client.contains("CopyCodec.FailurePayload"));
    assert!(client.contains("CopyCodec.MessageEndOperations"));
    assert!(client.contains("CopyCodec.MessageItemOperations"));
    assert!(provider.contains("IDuplexCall<byte, uint, bool, string,"));
    assert!(provider.contains(
        "ExchangeOperations.Create<byte, uint, bool, string, global::Typeport.Duplex.Unit, Failure>"
    ));
    assert!(provider.contains("base.StartDuplex<byte, uint, bool, string,"));
}

#[test]
fn should_emit_only_the_declared_handshake_segments() {
    for (segment, payload) in [("open", "Open"), ("ack", "Ack"), ("refuse", "Refusal")] {
        let declaration = if segment == "refuse" {
            "enum Token { Expired }"
        } else {
            "struct Token { id: u32 }"
        };
        let source = format!(
            "use core 1.0;\nprotocol Gate = \"gate\" {{ {segment} Token; client Visitor {{}} provider Guard {{}} }}\n{declaration}"
        );
        let versions =
            VersionHistory::<Definition>::from_sources("gate", &[(Version::new(1, 0), &source)])
                .unwrap();
        let major = versions.find_major(1).unwrap();

        for role in [Role::Client, Role::Provider] {
            let module = Module::generate(major, role, "Tests", "gate")
                .unwrap()
                .to_string();

            assert!(module.contains(&format!("PayloadType<Token> {payload}Payload")));
            assert!(module.contains(&format!("PayloadOperations[] {{ {payload}Operations }}")));
            assert_eq!(
                module
                    .matches("public static readonly global::Typeport.Duplex.PayloadType")
                    .count(),
                1
            );
            assert_eq!(module.contains("Token open,"), segment == "open");
        }
    }
}

#[test]
fn should_reject_a_message_that_shadows_the_protocol_binding() {
    let source = r#"use core 1.0; protocol P = "p" { client User {} provider Server { message Binding {} } }"#;
    let versions =
        VersionHistory::<Definition>::from_sources("p", &[(Version::new(1, 0), source)]).unwrap();
    let error = Module::generate(versions.find_major(1).unwrap(), Role::Client, "Tests", "p")
        .err()
        .expect("a message cannot shadow a generated member");

    assert!(error.contains("`Binding`"));
}

#[test]
fn should_reject_a_codec_name_that_conflicts_with_a_schema_type() {
    let source = "use core 1.0;\nprotocol P = \"p\" { client User {} provider Server { message Read {} } }\nstruct ReadCodec {}";
    let versions =
        VersionHistory::<Definition>::from_sources("p", &[(Version::new(1, 0), source)]).unwrap();
    let major = versions.find_major(1).unwrap();

    assert!(
        Module::generate(major, Role::Client, "Tests", "p")
            .err()
            .unwrap()
            .contains("ReadCodec")
    );
}

#[test]
fn should_require_the_login_router_and_emit_the_client_payloads() {
    let major = DefinitionFixture::load_major("login", 1);

    let provider = Module::generate(major, Role::Provider, "Tests", "login 1.0")
        .unwrap()
        .to_string();

    assert!(
        provider.contains("HandshakeDecision<Session, Denial>> HandleHandshake(Credentials open")
    );
    assert_eq!(provider.matches("public ServiceChannel(").count(), 1);
    assert!(provider.contains("ServiceRouter router"));

    let client = Module::generate(major, Role::Client, "Tests", "login 1.0")
        .unwrap()
        .to_string();

    assert!(client.contains("Transport transport, Credentials open,"));
    assert!(client.contains("public Session? Ack"));
    assert!(client.contains("public Denial? Denial"));
    assert!(client.contains("GeneratedClientCode_1_0"));
    assert!(!client.contains("ProviderChannel"));
}

#[test]
fn should_refuse_a_variant_named_as_its_payload_type() {
    let source = "use core 1.0;\nprotocol P = \"p\" {\n    provider Server {\n        message Request { value: Reply }\n    }\n    client User {}\n}\nunion Reply {\n    Text(Text),\n}\nstruct Text {\n    text: string,\n}\n";
    let versions = VersionHistory::<Definition>::from_sources("p", &[(Version::new(1, 0), source)])
        .expect("the definition loads");

    let error = Module::generate(
        versions.find_major(1).expect("major 1"),
        Role::Provider,
        "Tests",
        "p 1.0",
    )
    .err()
    .expect("reject a shadowed payload before rendering");

    assert!(error.contains("the variant `Text` of `Reply` shadows its payload type"));
}

#[test]
fn should_reserve_patterns_only_when_a_pattern_table_is_emitted() {
    for (field, has_patterns) in [
        ("text: string", false),
        (r#"text: string(match "^[a-z]+$")"#, true),
    ] {
        let source = format!(
            r#"use core 1.0; protocol P = "p" {{ provider Server {{}} client User {{}} }} struct Patterns {{ {field}, }}"#
        );
        let versions =
            VersionHistory::<Definition>::from_sources("p", &[(Version::new(1, 0), &source)])
                .unwrap();
        let major = versions.find_major(1).unwrap();
        let result = Module::generate(major, Role::Client, "Tests", "p");

        assert_eq!(result.is_err(), has_patterns);
        if let Err(error) = result {
            assert!(error.contains("`Patterns`"));
        }
    }
}
