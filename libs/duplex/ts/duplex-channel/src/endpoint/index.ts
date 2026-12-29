export type {
  AckControl,
  HandshakeControl,
  HandshakeInput,
  ListenControl,
  OpenControl,
  RefuseControl
} from './transition/control.js';
export type {
  AckScope,
  AttemptCompletion,
  AttemptScope,
  HandshakeScope,
  SessionDefinition,
  SessionScope
} from './transition/scope.js';
export type { ConnectionRole } from './policy.js';
export type { Callback, Disposable } from '@typeport/emitter';
export { HandshakePayload, NO_BYTES } from '../codec/value.js';
export type { InterceptResult, MessageCatalog } from '../session/catalog.js';
export { type AnyMessage, VersionNumber } from '@typeport/duplex-core';
export { VersionTable } from '../version/table.js';

export { FrameKind } from '@typeport/duplex-core/wire';
export { NO_CONNECTION } from '@typeport/duplex-transport/endpoint';
export { ChannelSettings, type ValidationPolicy } from '../configuration/settings.js';
