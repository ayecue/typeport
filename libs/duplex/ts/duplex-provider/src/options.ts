import type { ChannelOptions, MessageRouter } from '@typeport/duplex-channel';
import type { AckOf, IHandshake, OpenOf, PeerOf, Protocol } from '@typeport/duplex-core';
import type { HandshakeHandler } from './handshake/chain.js';
import type { Migration } from './migration/step.js';

export interface ProviderBaseOptions<P extends Protocol, L extends PeerOf<P>> extends ChannelOptions {
  readonly routers?: readonly MessageRouter<P, L>[];
  readonly migrations?: readonly Migration[];
  readonly open?: never;
}

export type ProviderOptions<P extends Protocol, L extends PeerOf<P>> = P['handshake'] extends IHandshake
  ? ProviderBaseOptions<P, L> & { readonly handshakeHandlers?: readonly HandshakeHandler<OpenOf<P>, AckOf<P>>[] }
  : ProviderBaseOptions<P, L> & { readonly handshakeHandlers?: never };
