use typecast_binary::{BinaryReader, BinaryWriter};
use typecast_core::{Decode, Encode};
use typedef_core::Fixed32;

use crate::connection_id::ConnectionId;
use crate::definition::{self, Role};
use crate::error::Error;

const NO_ALIAS: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Route {
    pub(crate) from: Role,
    pub(crate) channel: u32,
    pub(crate) connection: Option<ConnectionId>,
}

impl Route {
    fn write(self, writer: &mut BinaryWriter) -> Result<(), Error> {
        definition::Route {
            from: self.from,
            channel: Fixed32(self.channel),
            connection: Fixed32(ConnectionId::to_u32(self.connection)),
        }
        .encode(writer)?;

        Ok(())
    }

    pub(crate) fn read(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        let route = definition::Route::decode(reader)?;

        Ok(Self {
            from: route.from,
            channel: route.channel.0,
            connection: ConnectionId::new(route.connection.0),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SliceKey {
    NoAlias(Route),
    Announcement(u32, Route),
    Alias(u32),
}

impl SliceKey {
    pub(crate) fn write(self, writer: &mut BinaryWriter) -> Result<(), Error> {
        match self {
            Self::NoAlias(route) => {
                writer.write_u32(NO_ALIAS);

                route.write(writer)
            }
            Self::Announcement(alias, route) => {
                writer.write_u32(alias * 2 - 1);

                route.write(writer)
            }
            Self::Alias(alias) => {
                writer.write_u32(alias * 2);

                Ok(())
            }
        }
    }

    pub(crate) fn read(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        Ok(match reader.read_u32()? {
            NO_ALIAS => Self::NoAlias(Route::read(reader)?),
            key if key % 2 == 1 => Self::Announcement(key.div_ceil(2), Route::read(reader)?),
            key => Self::Alias(key / 2),
        })
    }
}
