use std::ops::Range;

use typecast_binary::{BinaryReader, BinaryWriter};

use crate::error::Error;
use crate::frame::Route;

const NO_ALIAS: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceKey {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slice {
    pub key: SliceKey,
    pub frames: Range<usize>,
}
