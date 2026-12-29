import type { ConnectionActive, ConnectionEnd, ConnectionInit } from '@typeport/duplex-channel';
import type { ConnectionFailure } from './failure.js';

export type ClientState<Ack = unknown, Refusal = unknown> =
  ConnectionInit | ConnectionActive<Ack> | ConnectionFailure<Refusal> | ConnectionEnd;
