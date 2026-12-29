use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::rc::Rc;

use duplex_channel::endpoint::InterceptOutcome;
use duplex_core::{ErrorCode, Message, MessageSegment, Peer, Protocol, ProviderSide, Role};
use duplex_transport::Driver;
use typecast_binary::Binary;
use typecast_core::{Codec, Decode, Encode};

use super::{Migration, MigrationContext, MigrationFailure};
use crate::Provider;

type HandshakeFn<S> = Rc<dyn Fn(&mut S, &[u8], u16, u16) -> Result<Vec<u8>, ErrorCode>>;
type SegmentFn<S, C> = Rc<
    dyn Fn(
        &mut S,
        &mut <C as Codec>::Reader<'_>,
        &mut <C as Codec>::Writer,
    ) -> Result<u32, ErrorCode>,
>;

type InterceptFn<S> = Rc<dyn Fn(&mut S, &[u8], u16) -> InterceptOutcome>;

struct BuilderTable<S, C: Codec> {
    open: Option<HandshakeFn<S>>,
    ack: Option<HandshakeFn<S>>,
    refusal: Option<HandshakeFn<S>>,
    segments: HashMap<(MessageSegment, Role, u32), SegmentFn<S, C>>,
    older_ids: HashMap<(Role, u32), u32>,
    intercepts: HashMap<u32, InterceptFn<S>>,
}

impl<S, C: Codec> Default for BuilderTable<S, C> {
    fn default() -> Self {
        Self {
            open: None,
            ack: None,
            refusal: None,
            segments: HashMap::new(),
            older_ids: HashMap::new(),
            intercepts: HashMap::new(),
        }
    }
}

/// Standalone typed builder for hand-written (stateless or per-connection stateful)
/// protocol migrations between any two majors (`Older -> Newer`, including multi-major jumps).
pub struct MigrationBuilder<Older, Newer, S = (), C: Codec = Binary>
where
    Older: Peer<Side = ProviderSide>,
    Newer: Peer<Side = ProviderSide>,
    S: 'static,
{
    state_factory: Rc<dyn Fn(&MigrationContext) -> S>,
    table: BuilderTable<S, C>,
    _marker: PhantomData<fn() -> (Older, Newer)>,
}

impl<Older, Newer, C: Codec> MigrationBuilder<Older, Newer, (), C>
where
    Older: Peer<Side = ProviderSide>,
    Newer: Peer<Side = ProviderSide>,
{
    #[must_use]
    pub fn stateless() -> Self {
        Self::new(|_| ())
    }
}

impl<Older, Newer, S, C: Codec> MigrationBuilder<Older, Newer, S, C>
where
    Older: Peer<Side = ProviderSide>,
    Newer: Peer<Side = ProviderSide>,
    S: 'static,
{
    #[must_use]
    pub fn new(state_factory: impl Fn(&MigrationContext) -> S + 'static) -> Self {
        Self {
            state_factory: Rc::new(state_factory),
            table: BuilderTable::default(),
            _marker: PhantomData,
        }
    }

    /// Encodes any `Encode<C>` value at `minor` into wire bytes (useful inside `.intercept(...)`).
    pub fn encode_value<T: Encode<C>>(value: &T, minor: u16) -> Result<Vec<u8>, ErrorCode> {
        let mut writer = C::create_writer(Vec::new(), minor);

        value
            .encode(&mut writer)
            .map_err(MigrationFailure::from_codec)?;

        Ok(C::into_bytes(writer))
    }

    /// Migrates the `open` handshake payload from `Older` to `Newer`.
    #[must_use]
    pub fn open<F>(mut self, f: F) -> Self
    where
        <Older::Protocol as Protocol>::Open: Decode<C>,
        <Newer::Protocol as Protocol>::Open: Encode<C>,
        F: Fn(
                &mut S,
                <Older::Protocol as Protocol>::Open,
            ) -> Result<<Newer::Protocol as Protocol>::Open, ErrorCode>
            + 'static,
    {
        self.table.open = Some(Rc::new(move |state, payload, read_minor, write_minor| {
            let mut reader = C::create_reader(payload, read_minor, false);
            let value = <<Older::Protocol as Protocol>::Open as Decode<C>>::decode(&mut reader)
                .map_err(MigrationFailure::from_codec)?;

            C::verify_end(&reader).map_err(|_| ErrorCode::MalformedMessage)?;

            let migrated = f(state, value)?;
            let mut writer = C::create_writer(Vec::new(), write_minor);

            migrated
                .encode(&mut writer)
                .map_err(MigrationFailure::from_codec)?;

            Ok(C::into_bytes(writer))
        }));

        self
    }

    /// Migrates the `ack` handshake payload from `Newer` to `Older`.
    #[must_use]
    pub fn ack<F>(mut self, f: F) -> Self
    where
        <Newer::Protocol as Protocol>::Ack: Decode<C>,
        <Older::Protocol as Protocol>::Ack: Encode<C>,
        F: Fn(
                &mut S,
                <Newer::Protocol as Protocol>::Ack,
            ) -> Result<<Older::Protocol as Protocol>::Ack, ErrorCode>
            + 'static,
    {
        self.table.ack = Some(Rc::new(move |state, payload, read_minor, write_minor| {
            let mut reader = C::create_reader(payload, read_minor, false);
            let value = <<Newer::Protocol as Protocol>::Ack as Decode<C>>::decode(&mut reader)
                .map_err(MigrationFailure::from_codec)?;

            C::verify_end(&reader).map_err(|_| ErrorCode::MalformedMessage)?;

            let migrated = f(state, value)?;
            let mut writer = C::create_writer(Vec::new(), write_minor);

            migrated
                .encode(&mut writer)
                .map_err(MigrationFailure::from_codec)?;

            Ok(C::into_bytes(writer))
        }));

        self
    }

    /// Migrates the `refuse` denial payload from `Newer` to `Older`.
    #[must_use]
    pub fn refusal<F>(mut self, f: F) -> Self
    where
        <Newer::Protocol as Protocol>::Refusal: Decode<C>,
        <Older::Protocol as Protocol>::Refusal: Encode<C>,
        F: Fn(
                &mut S,
                <Newer::Protocol as Protocol>::Refusal,
            ) -> Result<<Older::Protocol as Protocol>::Refusal, ErrorCode>
            + 'static,
    {
        self.table.refusal = Some(Rc::new(move |state, payload, read_minor, write_minor| {
            let mut reader = C::create_reader(payload, read_minor, false);
            let value = <<Newer::Protocol as Protocol>::Refusal as Decode<C>>::decode(&mut reader)
                .map_err(MigrationFailure::from_codec)?;

            C::verify_end(&reader).map_err(|_| ErrorCode::MalformedMessage)?;

            let migrated = f(state, value)?;
            let mut writer = C::create_writer(Vec::new(), write_minor);

            migrated
                .encode(&mut writer)
                .map_err(MigrationFailure::from_codec)?;

            Ok(C::into_bytes(writer))
        }));

        self
    }

    /// Registers a provider-bound message (`OlderMsg -> NewerMsg`) conversion.
    #[must_use]
    pub fn provider_message<OlderMsg, NewerMsg, F>(mut self, f: F) -> Self
    where
        OlderMsg: Message + Decode<C> + 'static,
        NewerMsg: Message + Encode<C> + 'static,
        F: Fn(&mut S, OlderMsg) -> Result<NewerMsg, ErrorCode> + 'static,
    {
        self.table
            .older_ids
            .insert((Role::Provider, NewerMsg::ID), OlderMsg::ID);
        self.table.segments.insert(
            (MessageSegment::Message, Role::Provider, OlderMsg::ID),
            Rc::new(move |state, reader, writer| {
                let value = OlderMsg::decode(reader).map_err(MigrationFailure::from_codec)?;
                let migrated = f(state, value)?;

                migrated
                    .encode(writer)
                    .map_err(MigrationFailure::from_codec)?;

                Ok(NewerMsg::ID)
            }),
        );

        self
    }

    /// Registers a client-bound message (`NewerMsg -> OlderMsg`) conversion.
    #[must_use]
    pub fn client_message<OlderMsg, NewerMsg, F>(mut self, f: F) -> Self
    where
        OlderMsg: Message + Encode<C> + 'static,
        NewerMsg: Message + Decode<C> + 'static,
        F: Fn(&mut S, NewerMsg) -> Result<OlderMsg, ErrorCode> + 'static,
    {
        self.table
            .older_ids
            .insert((Role::Client, NewerMsg::ID), OlderMsg::ID);
        self.table.segments.insert(
            (MessageSegment::Message, Role::Client, NewerMsg::ID),
            Rc::new(move |state, reader, writer| {
                let value = NewerMsg::decode(reader).map_err(MigrationFailure::from_codec)?;
                let migrated = f(state, value)?;

                migrated
                    .encode(writer)
                    .map_err(MigrationFailure::from_codec)?;

                Ok(OlderMsg::ID)
            }),
        );

        self
    }

    /// Registers a segment conversion for a provider-bound message (e.g. `ResponseEnd`: `Newer -> Older`, `MessageItem`: `Older -> Newer`).
    #[must_use]
    pub fn provider_segment<OlderMsg, NewerMsg, FromVal, ToVal, F>(
        mut self,
        segment: MessageSegment,
        f: F,
    ) -> Self
    where
        OlderMsg: Message + 'static,
        NewerMsg: Message + 'static,
        FromVal: Decode<C> + 'static,
        ToVal: Encode<C> + 'static,
        F: Fn(&mut S, FromVal) -> Result<ToVal, ErrorCode> + 'static,
    {
        self.table
            .older_ids
            .insert((Role::Provider, NewerMsg::ID), OlderMsg::ID);

        let (key_id, out_id) = if segment.is_response() {
            (NewerMsg::ID, OlderMsg::ID)
        } else {
            (OlderMsg::ID, NewerMsg::ID)
        };

        self.table.segments.insert(
            (segment, Role::Provider, key_id),
            Rc::new(move |state, reader, writer| {
                let value = FromVal::decode(reader).map_err(MigrationFailure::from_codec)?;
                let migrated = f(state, value)?;

                migrated
                    .encode(writer)
                    .map_err(MigrationFailure::from_codec)?;

                Ok(out_id)
            }),
        );

        self
    }

    /// Registers a segment conversion for a client-bound message (e.g. `ResponseEnd`: `Older -> Newer`, `MessageItem`: `Newer -> Older`).
    #[must_use]
    pub fn client_segment<OlderMsg, NewerMsg, FromVal, ToVal, F>(
        mut self,
        segment: MessageSegment,
        f: F,
    ) -> Self
    where
        OlderMsg: Message + 'static,
        NewerMsg: Message + 'static,
        FromVal: Decode<C> + 'static,
        ToVal: Encode<C> + 'static,
        F: Fn(&mut S, FromVal) -> Result<ToVal, ErrorCode> + 'static,
    {
        self.table
            .older_ids
            .insert((Role::Client, NewerMsg::ID), OlderMsg::ID);

        let (key_id, out_id) = if segment.is_response() {
            (OlderMsg::ID, NewerMsg::ID)
        } else {
            (NewerMsg::ID, OlderMsg::ID)
        };

        self.table.segments.insert(
            (segment, Role::Client, key_id),
            Rc::new(move |state, reader, writer| {
                let value = FromVal::decode(reader).map_err(MigrationFailure::from_codec)?;
                let migrated = f(state, value)?;

                migrated
                    .encode(writer)
                    .map_err(MigrationFailure::from_codec)?;

                Ok(out_id)
            }),
        );

        self
    }

    /// Intercepts an inbound legacy provider-bound message directly before normal migration/routing.
    #[must_use]
    pub fn intercept<OlderMsg, F>(mut self, f: F) -> Self
    where
        OlderMsg: Message + Decode<C> + 'static,
        F: Fn(&mut S, OlderMsg, u16) -> InterceptOutcome + 'static,
    {
        self.table.intercepts.insert(
            OlderMsg::ID,
            Rc::new(move |state, body, minor| {
                let mut reader = C::create_reader(body, minor, false);
                let Ok(value) = OlderMsg::decode(&mut reader) else {
                    return InterceptOutcome::Reject(ErrorCode::MalformedMessage);
                };

                if C::verify_end(&reader).is_err() {
                    return InterceptOutcome::Reject(ErrorCode::MalformedMessage);
                }

                f(state, value, minor)
            }),
        );

        self
    }

    /// Builds a per-connection factory closure suitable for [`Provider::migrate_per_connection`].
    pub fn build(
        self,
    ) -> impl Fn(&MigrationContext) -> BuiltMigration<Older, Newer, S, C> + 'static {
        let state_factory = self.state_factory;
        let table = Rc::new(self.table);

        move |context| BuiltMigration {
            state: RefCell::new((state_factory)(context)),
            table: Rc::clone(&table),
            _marker: PhantomData,
        }
    }

    /// Registers this custom migration directly on a [`Provider`].
    pub fn attach<P: Peer<Side = ProviderSide>, D: Driver>(self, provider: &mut Provider<P, D, C>) {
        provider.migrate_per_connection(self.build());
    }
}

/// Concrete [`Migration`] instance created per connection by [`MigrationBuilder`].
pub struct BuiltMigration<Older, Newer, S, C: Codec>
where
    Older: Peer<Side = ProviderSide>,
    Newer: Peer<Side = ProviderSide>,
    S: 'static,
{
    state: RefCell<S>,
    table: Rc<BuilderTable<S, C>>,
    _marker: PhantomData<fn() -> (Older, Newer)>,
}

impl<Older, Newer, S, C: Codec> Migration<C> for BuiltMigration<Older, Newer, S, C>
where
    Older: Peer<Side = ProviderSide>,
    Newer: Peer<Side = ProviderSide>,
    S: 'static,
{
    type Newer = Newer;
    type Older = Older;

    fn migrate(
        &self,
        segment: MessageSegment,
        receiver: Role,
        type_id: u32,
        reader: &mut C::Reader<'_>,
        writer: &mut C::Writer,
    ) -> Result<u32, ErrorCode> {
        let Some(handler) = self.table.segments.get(&(segment, receiver, type_id)) else {
            return Err(ErrorCode::UnsupportedVersion);
        };
        let mut state = self.state.borrow_mut();

        handler(&mut state, reader, writer)
    }

    fn find_older_message(&self, receiver: Role, type_id: u32) -> Option<u32> {
        self.table.older_ids.get(&(receiver, type_id)).copied()
    }

    fn migrate_open(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        let Some(handler) = &self.table.open else {
            return Ok(payload.to_vec());
        };
        let mut state = self.state.borrow_mut();

        handler(&mut state, payload, read_minor, write_minor)
    }

    fn migrate_ack(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        let Some(handler) = &self.table.ack else {
            return Ok(payload.to_vec());
        };
        let mut state = self.state.borrow_mut();

        handler(&mut state, payload, read_minor, write_minor)
    }

    fn migrate_refusal(
        &self,
        payload: &[u8],
        read_minor: u16,
        write_minor: u16,
    ) -> Result<Vec<u8>, ErrorCode> {
        let Some(handler) = &self.table.refusal else {
            return Ok(payload.to_vec());
        };
        let mut state = self.state.borrow_mut();

        handler(&mut state, payload, read_minor, write_minor)
    }

    fn intercept_message(&self, type_id: u32, body: &[u8], minor: u16) -> InterceptOutcome {
        let Some(handler) = self.table.intercepts.get(&type_id) else {
            return InterceptOutcome::Pass;
        };
        let mut state = self.state.borrow_mut();

        handler(&mut state, body, minor)
    }
}
