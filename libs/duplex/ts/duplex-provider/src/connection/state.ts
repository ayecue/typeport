import type { ConnectionActive, ConnectionEnd, ConnectionInit } from '@typeport/duplex-channel';

/** A provider reports a denied or failed attempt to the client alone, so none of its states is a failure. */
export type ProviderState = ConnectionInit | ConnectionActive<undefined> | ConnectionEnd;
