use std::collections::BTreeMap;

use typecast_binary::{BinaryReader, BinaryWriter, Error};
use typecast_core::{BorrowDecode, Decode, Encode};

use super::codec::{PayloadCodec, PayloadRef};
use super::definition::{Catalog, Containers, Entry, Marker, Node, Payload, Tag};
use super::integrated;

type Invalidation = fn(&mut Containers, Entry);

pub struct NestedSample;

impl NestedSample {
    pub fn create_payloads() -> Vec<Payload> {
        let entry = Self::create_entry("é");

        vec![
            Payload::Empty,
            Payload::One(entry.clone()),
            Payload::Optional(None),
            Payload::Optional(Some(entry.clone())),
            Payload::Listed(vec![]),
            Payload::Listed(vec![Some(entry.clone()), None]),
            Payload::Indexed(BTreeMap::from([
                ("東".into(), entry.clone()),
                ("🙂".into(), Self::create_entry("b")),
            ])),
            Payload::Many {
                entries: vec![entry.clone(), Self::create_entry("c")],
                lookup: BTreeMap::from([(Tag::Alpha, entry.clone()), (Tag::Beta, entry.clone())]),
                optional: Some(entry),
            },
            Payload::Nested(vec![Self::create_containers(), Self::create_containers()]),
        ]
    }

    pub fn create_entry(label: &str) -> Entry {
        Entry {
            label: label.into(),
            tag: Tag::Beta,
            note: Some("漢🙂".into()),
        }
    }

    pub fn create_containers() -> Containers {
        let entry = Self::create_entry("entry");
        let leaf = Node {
            name: "leaf".into(),
            children: vec![],
            links: BTreeMap::new(),
        };

        Containers {
            entries: vec![entry.clone(), Self::create_entry("é")],
            unbounded: vec![entry.clone()],
            optional_entries: vec![None, Some(entry.clone())],
            tags: vec![Tag::Alpha, Tag::Beta],
            markers: vec![Marker { level: 1 }, Marker { level: 9 }],
            by_name: BTreeMap::from([("名".into(), entry.clone())]),
            by_tag: BTreeMap::from([(Tag::Alpha, "é".into()), (Tag::Beta, "🙂".into())]),
            marked_tags: BTreeMap::from([(Tag::Beta, Marker { level: 5 })]),
            catalogs: BTreeMap::from([(
                "目".into(),
                Catalog {
                    names: BTreeMap::from([("é".into(), "東".into())]),
                    pages: vec!["é".into()],
                },
            )]),
            groups: BTreeMap::from([("群".into(), vec![Some(entry.clone()), None])]),
            matrix: vec![vec![], vec![entry.clone(), entry.clone()]],
            layers: vec![
                BTreeMap::from([("層".into(), Some(entry.clone())), ("空".into(), None)]),
                BTreeMap::new(),
            ],
            nullable: Some(vec![entry.clone()]),
            omitted: Some(Some(BTreeMap::from([
                (Tag::Alpha, None),
                (Tag::Beta, Some(entry)),
            ]))),
            tree: Node {
                name: "root".into(),
                children: vec![leaf.clone()],
                links: BTreeMap::from([("葉".into(), leaf)]),
            },
        }
    }

    /// Payloads whose decoding fails, with the path of the invalid value.
    pub fn create_invalid_payloads() -> Vec<(Payload, Vec<u32>)> {
        let entry = Self::create_entry("a");
        let unnamed_entry = Self::create_entry("");
        let long_text = "too long!".to_owned();
        let containers: [(Invalidation, &[u32]); 14] = [
            (|value, _| value.entries.clear(), &[0]),
            (|value, invalid| value.entries[1] = invalid, &[0, 1, 0]),
            (|value, invalid| value.unbounded[0] = invalid, &[1, 0, 0]),
            (
                |value, invalid| value.optional_entries[1] = Some(invalid),
                &[2, 1, 0],
            ),
            (|value, _| value.tags = vec![Tag::Alpha; 5], &[3]),
            (|value, _| value.markers[1].level = 10, &[4, 1, 0]),
            (
                |value, invalid| {
                    value.by_name.insert("名".into(), invalid);
                },
                &[5, 0, 0],
            ),
            (
                |value, _| {
                    value.by_tag.insert(Tag::Beta, "too long!".into());
                },
                &[6, 1],
            ),
            (
                |value, _| {
                    value.marked_tags.insert(Tag::Beta, Marker { level: 0 });
                },
                &[7, 0, 0],
            ),
            (
                |value, _| {
                    value.groups.insert("群".into(), vec![]);
                },
                &[9, 0],
            ),
            (
                |value, invalid| value.matrix[1][1] = invalid,
                &[10, 1, 1, 0],
            ),
            (
                |value, invalid| {
                    value.layers[0].insert("空".into(), Some(invalid));
                },
                &[11, 0, 1, 0],
            ),
            (
                |value, invalid| value.nullable = Some(vec![invalid]),
                &[12, 0, 0],
            ),
            (
                |value, _| {
                    let leaf = value.tree.children[0].clone();

                    value.tree.children[0].children = vec![leaf; 3];
                },
                &[14, 1, 0, 1],
            ),
        ];

        let mut payloads = vec![
            (Payload::One(unnamed_entry.clone()), vec![0]),
            (Payload::Optional(Some(unnamed_entry.clone())), vec![0]),
            (
                Payload::Listed(vec![None, Some(unnamed_entry.clone())]),
                vec![1, 0],
            ),
            (Payload::Listed(vec![None, None, None]), vec![]),
            (
                Payload::Indexed(BTreeMap::from([(long_text, entry.clone())])),
                vec![0],
            ),
            (
                Payload::Many {
                    entries: vec![],
                    lookup: BTreeMap::from([(Tag::Alpha, entry), (Tag::Beta, unnamed_entry)]),
                    optional: None,
                },
                vec![1, 1, 0],
            ),
        ];

        payloads.extend(containers.into_iter().map(|(invalidate, path)| {
            let mut invalid_containers = Self::create_containers();

            invalidate(&mut invalid_containers, Self::create_entry(""));

            (
                Payload::Nested(vec![Self::create_containers(), invalid_containers]),
                [&[1], path].concat(),
            )
        }));

        payloads
    }

    pub fn encode(payload: &Payload, minor: u16) -> Result<Vec<u8>, Error> {
        let mut writer = BinaryWriter::new();

        writer.set_minor(minor);
        PayloadCodec::encode(payload, &mut writer)?;

        Ok(writer.into_bytes())
    }

    pub fn encode_integrated(payload: &integrated::Payload, minor: u16) -> Result<Vec<u8>, Error> {
        let mut writer = BinaryWriter::new();

        writer.set_minor(minor);
        payload.encode(&mut writer)?;

        Ok(writer.into_bytes())
    }

    pub fn decode(reader: &mut BinaryReader<'_>) -> Result<Payload, Error> {
        let payload = PayloadCodec::decode(reader)?;

        reader.verify_end()?;

        Ok(payload)
    }

    pub fn decode_ref<'a>(reader: &mut BinaryReader<'a>) -> Result<PayloadRef<'a>, Error> {
        let payload = PayloadCodec::decode_ref(reader)?;

        reader.verify_end()?;

        Ok(payload)
    }

    pub fn decode_integrated(reader: &mut BinaryReader<'_>) -> Result<integrated::Payload, Error> {
        let payload = integrated::Payload::decode(reader)?;

        reader.verify_end()?;

        Ok(payload)
    }

    pub fn decode_integrated_ref<'a>(
        reader: &mut BinaryReader<'a>,
    ) -> Result<integrated::PayloadRef<'a>, Error> {
        let payload = integrated::PayloadRef::decode_ref(reader)?;

        reader.verify_end()?;

        Ok(payload)
    }

    /// Compares the four decoders by the error or the text of the value, as the modules declare separate types.
    pub fn assert_decoder_parity(reader: &BinaryReader<'_>) {
        let expected =
            Self::decode_integrated(&mut reader.clone()).map(|value| format!("{value:?}"));
        let expected_ref =
            Self::decode_integrated_ref(&mut reader.clone()).map(|value| format!("{value:?}"));

        assert_eq!(
            Self::decode(&mut reader.clone()).map(|value| format!("{value:?}")),
            expected
        );
        assert_eq!(
            Self::decode_ref(&mut reader.clone()).map(|value| format!("{value:?}")),
            expected_ref
        );
    }
}
