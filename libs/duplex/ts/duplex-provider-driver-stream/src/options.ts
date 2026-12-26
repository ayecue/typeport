import type { Transport, TransportOptions } from '@typeport/duplex-transport';
import type { StreamAttachment } from '@typeport/duplex-transport-stream';

export interface ProviderStreamOptions {
  readonly additionalAttachments?: readonly StreamAttachment[];
  readonly transport?: TransportOptions;
  /**
   * Destroy both streams on shutdown. Defaults to true for accept and false for adoption.
   * Borrowed pipes stay open and reserved until pending writes settle. Without a reader,
   * input stays paused so that bytes survive until the next consumer attaches.
   */
  readonly owned?: boolean;
}

export interface ConnectionScope {
  dispose(): void;
}

/** The listener owns every socket it accepts. */
export interface ListenOptions extends Omit<ProviderStreamOptions, 'owned'> {
  readonly host: string;
  readonly port: number;
  readonly maxConnections: number;
  readonly backlog: number;
  /** Zero disables the socket inactivity timeout. */
  readonly idleTimeoutMs: number;
  /** Cancels setup until the listener has bound. After that use dispose(). */
  readonly signal?: AbortSignal;
  configure(transport: Transport): ConnectionScope;
  /** Diagnostic only. Throwing or rejecting here cannot interrupt connection cleanup. */
  onError(error: unknown): void;
}
