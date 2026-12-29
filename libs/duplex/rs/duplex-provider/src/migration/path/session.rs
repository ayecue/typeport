use duplex_channel::endpoint::{InterceptOutcome, SessionCodec};
use duplex_core::{ErrorCode, MessageSegment, Role};
use duplex_transport::Error;

use super::MigrationSession;
use crate::migration::MigrationFailure;

impl MigrationSession {
    fn select_write_receiver(segment: MessageSegment) -> Role {
        if segment.is_response() {
            Role::Provider
        } else {
            Role::Client
        }
    }

    fn select_read_receiver(segment: MessageSegment) -> Role {
        if segment.is_response() {
            Role::Client
        } else {
            Role::Provider
        }
    }
}

impl SessionCodec for MigrationSession {
    fn encode_message(
        &self,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<(u32, Vec<u8>), Error> {
        self.migrate_down(MessageSegment::Message, Role::Client, type_id, body, minor)
            .map_err(MigrationFailure::map_code)
    }

    fn encode_segment(
        &self,
        segment: MessageSegment,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<Vec<u8>, Error> {
        let receiver = Self::select_write_receiver(segment);

        self.migrate_down(segment, receiver, type_id, body, minor)
            .map(|(_, bytes)| bytes)
            .map_err(MigrationFailure::map_code)
    }

    fn decode_message(
        &self,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<(u32, Vec<u8>), ErrorCode> {
        self.migrate_up(
            MessageSegment::Message,
            Role::Provider,
            type_id,
            body,
            minor,
        )
    }

    fn decode_segment(
        &self,
        segment: MessageSegment,
        type_id: u32,
        body: &[u8],
        minor: u16,
    ) -> Result<Vec<u8>, Error> {
        let receiver = Self::select_read_receiver(segment);
        let type_id = if segment.is_response() {
            self.find_oldest(receiver, type_id)
                .map_err(MigrationFailure::map_code)?
        } else {
            type_id
        };

        self.migrate_up(segment, receiver, type_id, body, minor)
            .map(|(_, bytes)| bytes)
            .map_err(MigrationFailure::map_code)
    }

    fn intercept_message(&self, type_id: u32, body: &[u8], minor: u16) -> InterceptOutcome {
        MigrationSession::intercept_message(self, type_id, body, minor)
    }
}
