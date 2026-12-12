export { Channel, type ChannelConstructor, type SendOptions, type Handle, type HandleOf } from './channel/index.js';
export { ChannelError, ChannelErrorKind, EntropyUnavailable } from './errors.js';
export { ErrorCode, Requirement, Role, Violation } from './definition.generated.js';
export { ConnectionStateKind, type ConnectionState } from './channel/connection/state.js';
export { Health } from './channel/connection/health.js';
export { ConnectionActive } from './channel/connection/active.js';
export { ConnectionEnd, ConnectionFailure } from './channel/connection/end.js';
export { VersionConflict, VersionRefusal, VersionSubject } from './channel/connection/version-refusal.js';
export { ConnectionInit } from './channel/connection/init.js';
export { IncomingStream, ResponseStream, ResponseWriter, StreamWriter } from './channel/streams/index.js';
export { Capabilities, Driver, type Receiver } from './driver/index.js';
export { Hub } from './hub/index.js';
export { Transport, type TransportOptions } from './transport/index.js';
export type { Relay } from './transport/relay.js';
export type { Work } from './transport/work-queue.js';
export { Security } from './security/secure.js';
export { SecurityRole, type SecurityOptions } from './security/handshake.js';
export {
  Bundle,
  DEFAULT_HEALTH_CHECK,
  DEFAULT_LIMITS,
  DEFAULT_MAX_MESSAGE,
  DEFAULT_STREAM_WINDOW,
  type ChannelOptions,
  type HealthCheck,
  type Limits
} from './channel/options.js';
export { Migration } from './migration/index.js';
export { RouteContext, Router, type NextHandler, type RouteResult } from './channel/router.js';
export { Message, MessageSegment, type ExchangeOf, type IMessage, type Reply } from './protocol/message.js';
export { BinaryPayloadCodec, HandshakeValue, type PayloadCodec } from './protocol/payload-codec.js';
export {
  ExchangeKind,
  type Exchange,
  type NoResponse,
  type ReplyOf,
  type StreamResponse,
  type StreamExchange,
  type ValueResponse
} from './protocol/exchange.js';
export {
  CORE,
  type AckOf,
  type IHandshake,
  type Inbound,
  type MessageOf,
  type OpenOf,
  type PeerOf,
  type Protocol,
  type RefusalOf,
  type RemoteOf,
  type SecurityLevel,
  type TransportFlavour,
  type VersionInfo,
  type VersionNumber
} from './protocol/index.js';

/** Code generated for the runtime contract 0.1 imports this constant, so a runtime without it fails to load. */
export const GENERATED_CODE_0_1 = true;
