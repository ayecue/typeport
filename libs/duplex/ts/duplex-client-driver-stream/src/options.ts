import type { ConnectionOptions } from 'node:tls';

import type { TransportOptions } from '@typeport/duplex-transport';
import type { StreamAttachment } from '@typeport/duplex-transport-stream';

export interface ClientStreamOptions {
  readonly additionalAttachments?: readonly StreamAttachment[];
  readonly transport?: TransportOptions;
  /**
   * Destroy both adopted streams on shutdown. Defaults to false.
   * Borrowed pipes stay open and reserved until pending writes settle. Without a reader,
   * input stays paused so that bytes survive until the next consumer attaches.
   */
  readonly owned?: boolean;
}

/** The client owns the socket until shutdown, including during connection setup. */
export interface DialOptions extends Omit<ClientStreamOptions, 'owned'> {
  readonly host: string;
  readonly port: number;
  readonly signal?: AbortSignal;
  readonly tls?: Omit<ConnectionOptions, 'host' | 'port' | 'path' | 'socket' | 'signal'>;
}
