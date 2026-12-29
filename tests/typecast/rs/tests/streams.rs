use std::collections::BTreeMap;
use std::path::Path;
use std::{env, fs};

use serde::Deserialize;
use typecast_binary::{Binary, LengthEnvelope};
use typecast_core::{Codec, Envelope};
use typecast_json::{Json, NewlineEnvelope};
use typecast_stream::{OutboundRecord, RecordStream};
use typecast_test_support::binary::declarations as bin_decl;
use typecast_test_support::json::declarations as json_decl;

#[derive(Deserialize)]
struct TypecastVector {
    complex: ComplexVector,
    streams: StreamVector,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ComplexVector {
    schema: String,
    name: String,
    max_chars: u32,
    greeting: String,
    extensions: Vec<String>,
    variable_key: String,
    variable_value: String,
    alias_key: String,
    alias_values: Vec<String>,
    text_per_line: u32,
    tags_per_line: u32,
    ratio: f64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct StreamVector {
    chunk_size: usize,
    text: String,
    file_path: String,
    file_append: bool,
}

fn load_vector() -> TypecastVector {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../vectors/compatibility.json");
    let text = fs::read_to_string(path).unwrap();

    serde_json::from_str(&text).unwrap()
}

fn build_binary_tool(v: &ComplexVector) -> bin_decl::Tool {
    bin_decl::Tool {
        schema: Some(v.schema.clone()),
        settings: bin_decl::Settings {
            name: v.name.clone(),
            max_chars: v.max_chars,
            greeting: v.greeting.clone(),
            level: Some(bin_decl::Level::Warning),
            signal: bin_decl::Signal::Hang,
            extensions: v.extensions.clone(),
            levels: BTreeMap::from([
                (bin_decl::Level::Error, bin_decl::Signal::Kill),
                (bin_decl::Level::Warning, bin_decl::Signal::Hang),
            ]),
            features: BTreeMap::from([
                (bin_decl::Feature::NumberLiterals, true),
                (bin_decl::Feature::StrictMode, false),
            ]),
            variables: BTreeMap::from([(v.variable_key.clone(), v.variable_value.clone())]),
            aliases: Some(BTreeMap::from([(
                v.alias_key.clone(),
                v.alias_values.clone(),
            )])),
            line_limits: Some(bin_decl::LineLimits {
                text_per_line: v.text_per_line,
                tags_per_line: Some(v.tags_per_line),
            }),
            ratio: v.ratio,
        },
        dialect: bin_decl::Dialect::MiniScript,
    }
}

fn build_json_tool(v: &ComplexVector) -> json_decl::Tool {
    json_decl::Tool {
        schema: Some(v.schema.clone()),
        settings: json_decl::Settings {
            name: v.name.clone(),
            max_chars: v.max_chars,
            greeting: v.greeting.clone(),
            level: Some(json_decl::Level::Warning),
            signal: json_decl::Signal::Hang,
            extensions: v.extensions.clone(),
            levels: BTreeMap::from([
                (json_decl::Level::Error, json_decl::Signal::Kill),
                (json_decl::Level::Warning, json_decl::Signal::Hang),
            ]),
            features: BTreeMap::from([
                (json_decl::Feature::NumberLiterals, true),
                (json_decl::Feature::StrictMode, false),
            ]),
            variables: BTreeMap::from([(v.variable_key.clone(), v.variable_value.clone())]),
            aliases: Some(BTreeMap::from([(
                v.alias_key.clone(),
                v.alias_values.clone(),
            )])),
            line_limits: Some(json_decl::LineLimits {
                text_per_line: v.text_per_line,
                tags_per_line: Some(v.tags_per_line),
            }),
            ratio: v.ratio,
        },
        dialect: json_decl::Dialect::MiniScript,
    }
}

fn enclose_records<E: Envelope>(records: &[Vec<u8>]) -> Vec<u8> {
    let mut output = Vec::new();

    for payload in records {
        let mut record = OutboundRecord::from(payload.clone());

        RecordStream::<E>::enclose(&mut record);
        output.extend_from_slice(record.as_slice());
    }

    output
}

fn split_stream<E: Envelope>(bytes: &[u8], chunk_size: usize) -> Vec<Vec<u8>> {
    let mut stream = RecordStream::<E>::default();
    let mut records = Vec::new();

    for chunk in bytes.chunks(chunk_size) {
        let target = stream.prepare_read_target();
        let len = chunk.len();

        target[..len].copy_from_slice(chunk);
        stream
            .read(len, |record| records.push(record.as_ref().to_vec()))
            .unwrap();
    }

    assert_eq!(stream.unread_bytes(), 0);

    records
}

#[test]
fn should_preserve_complex_struct_and_union_streams_across_binary_and_json() {
    let vector = load_vector();

    // Complex Tool in Binary & JSON
    let bin_tool = build_binary_tool(&vector.complex);
    let json_tool = build_json_tool(&vector.complex);
    let tool_bin_bytes = Binary::to_bytes(&bin_tool).unwrap();
    let tool_json_bytes = Json::to_bytes(&json_tool).unwrap();

    assert_eq!(
        Binary::from_bytes::<bin_decl::Tool>(&tool_bin_bytes).unwrap(),
        bin_tool
    );
    assert_eq!(
        Json::from_bytes::<json_decl::Tool>(&tool_json_bytes).unwrap(),
        json_tool
    );

    let json_text = std::str::from_utf8(&tool_json_bytes).unwrap();

    assert!(json_text.contains("\"$schema\""));
    assert!(json_text.contains("\"miniscript\""));
    assert!(json_text.contains("\"number-literals\""));
    assert!(json_text.contains("\"Strict\""));

    // Framed Binary & NDJSON streams of Output union records
    let bin_outputs = vec![
        bin_decl::Output::Text(vector.streams.text.clone()),
        bin_decl::Output::File {
            path: vector.streams.file_path.clone(),
            append: vector.streams.file_append,
        },
        bin_decl::Output::Nothing,
    ];
    let json_outputs = vec![
        json_decl::Output::Text(vector.streams.text.clone()),
        json_decl::Output::File {
            path: vector.streams.file_path.clone(),
            append: vector.streams.file_append,
        },
        json_decl::Output::Nothing,
    ];

    let bin_payloads: Vec<Vec<u8>> = bin_outputs
        .iter()
        .map(|item| Binary::to_bytes(item).unwrap())
        .collect();
    let json_payloads: Vec<Vec<u8>> = json_outputs
        .iter()
        .map(|item| Json::to_bytes(item).unwrap())
        .collect();

    let bin_stream = enclose_records::<LengthEnvelope>(&bin_payloads);
    let ndjson_stream = enclose_records::<NewlineEnvelope>(&json_payloads);

    let decoded_bin: Vec<bin_decl::Output> =
        split_stream::<LengthEnvelope>(&bin_stream, vector.streams.chunk_size)
            .into_iter()
            .map(|r| Binary::from_bytes(&r).unwrap())
            .collect();

    assert_eq!(decoded_bin, bin_outputs);

    let decoded_json: Vec<json_decl::Output> =
        split_stream::<NewlineEnvelope>(&ndjson_stream, vector.streams.chunk_size)
            .into_iter()
            .map(|r| Json::from_bytes(&r).unwrap())
            .collect();

    assert_eq!(decoded_json, json_outputs);

    if let Some(folder) = env::var_os("TYPEPORT_EXCHANGE") {
        let root = Path::new(&folder);

        fs::write(root.join("tool.bin"), &tool_bin_bytes).unwrap();
        fs::write(root.join("tool.json"), &tool_json_bytes).unwrap();
        fs::write(root.join("outputs.bin.stream"), &bin_stream).unwrap();
        fs::write(root.join("outputs.ndjson"), &ndjson_stream).unwrap();

        if env::var_os("TYPEPORT_EXCHANGE_VERIFY").is_some() {
            for prefix in ["dotnet", "typescript"] {
                let peer_tool_bin = fs::read(root.join(format!("{prefix}-tool.bin"))).unwrap();

                assert_eq!(
                    Binary::from_bytes::<bin_decl::Tool>(&peer_tool_bin).unwrap(),
                    bin_tool
                );

                let peer_tool_json = fs::read(root.join(format!("{prefix}-tool.json"))).unwrap();

                assert_eq!(
                    Json::from_bytes::<json_decl::Tool>(&peer_tool_json).unwrap(),
                    json_tool
                );

                let peer_bin_stream =
                    fs::read(root.join(format!("{prefix}-outputs.bin.stream"))).unwrap();
                let peer_bin: Vec<bin_decl::Output> =
                    split_stream::<LengthEnvelope>(&peer_bin_stream, vector.streams.chunk_size)
                        .into_iter()
                        .map(|r| Binary::from_bytes(&r).unwrap())
                        .collect();

                assert_eq!(peer_bin, bin_outputs);

                let peer_ndjson = fs::read(root.join(format!("{prefix}-outputs.ndjson"))).unwrap();
                let peer_json: Vec<json_decl::Output> =
                    split_stream::<NewlineEnvelope>(&peer_ndjson, vector.streams.chunk_size)
                        .into_iter()
                        .map(|r| Json::from_bytes(&r).unwrap())
                        .collect();

                assert_eq!(peer_json, json_outputs);
            }
        }
    }
}
