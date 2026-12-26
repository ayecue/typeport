use std::collections::HashMap;

use super::reader::Reader;
use super::{Frame, Slice};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Route,
    Announcement(u32),
    Alias(u32),
}

#[derive(Debug, Default)]
pub struct AliasTable {
    routes: HashMap<u32, (u8, u32, u32)>,
}

impl AliasTable {
    pub fn read(&mut self, bytes: &[u8]) -> Vec<Slice> {
        self.read_with_keys(bytes)
            .into_iter()
            .map(|(_, slice)| slice)
            .collect()
    }

    pub fn read_with_keys(&mut self, bytes: &[u8]) -> Vec<(Key, Slice)> {
        let mut reader = Reader { bytes, position: 0 };
        let core = reader.read_byte();
        let count = reader.read_varuint_length();

        (0..count)
            .map(|index| {
                let key = reader.read_varuint_u32();
                let (key, route) = match key {
                    0 => (Key::Route, reader.read_route()),
                    key if key % 2 == 1 => {
                        let alias = key.div_ceil(2);
                        let route = reader.read_route();

                        self.routes.insert(alias, route);

                        (Key::Announcement(alias), route)
                    }
                    key => {
                        let alias = key / 2;
                        let route = *self
                            .routes
                            .get(&alias)
                            .unwrap_or_else(|| panic!("the alias {alias} was never announced"));

                        (Key::Alias(alias), route)
                    }
                };
                let length = if index + 1 == count {
                    bytes.len() - reader.position
                } else {
                    reader.read_varuint_length()
                };
                let frames = Frame::decode_all(&bytes[reader.position..reader.position + length]);

                reader.position += length;

                let (sender, channel, connection) = route;

                (
                    key,
                    Slice {
                        core,
                        channel,
                        sender,
                        connection,
                        frames,
                    },
                )
            })
            .collect()
    }
}
