export { GENERATED_CODE_1_0 } from './contract.js';
export { ErrorCode, Requirement, Role, Violation } from './definition.generated.js';
export { Capabilities } from './requirements/capabilities.js';
export { DEFAULT_HEALTH_CHECK, type HealthCheck, type TransportFlavour } from './protocol/flavour.js';
export {
  Message,
  MessageSegment,
  type AnyMessage,
  type ExchangeOf,
  type IMessage,
  type Reply
} from './protocol/message.js';
export { HandshakeValue, type IHandshake, type HandshakePayloadDescriptor } from './protocol/handshake.js';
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
  type AckOf,
  type Inbound,
  type MessageOf,
  type OpenOf,
  type PeerOf,
  type Protocol,
  type RefusalOf,
  type RemoteOf,
  SecurityLevel
} from './descriptor.js';
export { CORE, type VersionInfo, VersionNumber } from './protocol/version.js';
