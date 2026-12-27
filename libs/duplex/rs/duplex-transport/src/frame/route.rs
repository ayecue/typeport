use duplex_core::ConnectionId;
use typecast_binary::{BinaryReader, BinaryWriter};
use typedef_core::Fixed32;

use crate::codec::RouteCodec;
use crate::definition::{self, Role};
use crate::error::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Route {
    pub from: Role,
    pub channel: u32,
    pub connection: Option<ConnectionId>,
}

impl Route {
    pub(super) fn write(self, writer: &mut BinaryWriter) -> Result<(), Error> {
        RouteCodec::encode(
            &definition::Route {
                from: self.from,
                channel: Fixed32(self.channel),
                connection: Fixed32(ConnectionId::to_u32(self.connection)),
            },
            writer,
        )?;

        Ok(())
    }

    pub(crate) fn read(reader: &mut BinaryReader<'_>) -> Result<Self, Error> {
        let route = RouteCodec::decode(reader)?;

        Ok(Self {
            from: route.from,
            channel: route.channel.0,
            connection: ConnectionId::new(route.connection.0),
        })
    }
}
