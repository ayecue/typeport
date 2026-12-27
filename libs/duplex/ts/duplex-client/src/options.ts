import type { ChannelOptions, MessageRouter } from '@typeport/duplex-channel';
import type { OpenOf, PeerOf, Protocol } from '@typeport/duplex-core';

export interface ClientBaseOptions<P extends Protocol, L extends PeerOf<P>> extends ChannelOptions {
  readonly routers?: readonly MessageRouter<P, L>[];
  readonly handshakeHandlers?: never;
  readonly migrations?: never;
}

export type ClientOptions<P extends Protocol, L extends PeerOf<P>> = P['handshake'] extends { readonly hasOpen: true }
  ? ClientBaseOptions<P, L> & { readonly open: OpenOf<P> }
  : ClientBaseOptions<P, L> & { readonly open?: never };

export type ClientArguments<Options> = [Options] extends [{ readonly open: unknown }]
  ? [options: Options]
  : [options?: Options];
