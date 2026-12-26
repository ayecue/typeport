use std::cell::RefCell;
use std::ops::Range;

use duplex_core::{ConnectionId, ErrorCode};
use duplex_strategy::Bundle;

use super::WritePermit;
use crate::endpoint::EndpointTransport;
use crate::frame::{BatchReader, Control, FrameReader};
use crate::input::RemoteAliasTable;
use crate::{Driver, Error};

impl<D: Driver> EndpointTransport<D> {
    /// Reserve capacity for the entire original batch, including aliases and slices
    /// for other routes. A `false` result changes neither the input nor the alias table.
    pub fn try_forward(
        &self,
        batch: &[u8],
        bundle: Bundle,
        aliases: &RefCell<RemoteAliasTable>,
        mut observe: impl FnMut(Option<ConnectionId>, Range<usize>),
    ) -> Result<bool, Error> {
        let Some(id) = self.endpoint.id.get() else {
            return Err(Error::ChannelEnd(ErrorCode::ClosedChannel));
        };

        if !self.state().can_forward(id, batch.len()) {
            return Ok(false);
        }

        let slices = BatchReader::new(batch)?;

        if !slices.is_current_core() {
            self.state()
                .track_write(id, self.endpoint.role, self.endpoint.channel);

            return Ok(true);
        }

        // Validate every slice before committing the first one.
        for slice in slices {
            let mut frames = FrameReader::new(batch, slice?.frames);

            while frames.read_raw()?.is_some() {}
        }

        let permit = self.state().reserve_frame();
        // The usual single-slice batch needs no allocation.
        let mut first = None;
        let mut additional = Vec::new();

        for slice in BatchReader::new(batch)? {
            let slice = slice?;
            let Some(route) = aliases.borrow_mut().route(slice.key) else {
                continue;
            };

            if route.from != self.endpoint.role || route.channel != self.endpoint.channel {
                continue;
            }

            observe(route.connection, slice.frames.clone());
            self.check_registration()?;

            let entry = (route, slice.frames);

            if first.is_none() {
                first = Some(entry);
            } else {
                additional.push(entry);
            }
        }

        drop(permit);
        self.state()
            .forward_raw(id, self.endpoint.role, self.endpoint.channel, |writer| {
                let mut wrote = false;

                for (route, range) in first.into_iter().chain(additional) {
                    let mut frames = FrameReader::new(batch, range);

                    wrote |= writer.write_slice(route, bundle, |encoder| {
                        while let Some(frame) = frames.read_raw()? {
                            encoder.write_raw(frame.kind, &batch[frame.payload])?;
                        }

                        Ok(())
                    })?;
                }

                Ok(wrote)
            })?;

        Ok(true)
    }
}

impl<D: Driver> WritePermit<'_, D> {
    pub fn forward_close(
        self,
        connection: ConnectionId,
        reason: ErrorCode,
        bundle: Bundle,
    ) -> Result<(), Error> {
        let endpoint = self.endpoint;
        let Some(id) = endpoint.endpoint.id.get() else {
            return Err(Error::ChannelEnd(ErrorCode::ClosedChannel));
        };
        let route = endpoint.route(Some(connection));

        drop(self);

        endpoint
            .state()
            .forward_raw(id, route.from, route.channel, |writer| {
                writer.write_slice(route, bundle, |encoder| {
                    encoder.write_control(&Control::Close { reason })
                })
            })
    }
}
