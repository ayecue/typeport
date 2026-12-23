export type Downstream = 'long-poll' | 'events' | 'stream';

export interface HttpOptions {
  readonly url: string;
  readonly downstream: Downstream;
  readonly fetch?: typeof fetch;
  /** Includes each batch's length header. Defaults to the Rust server's 16 MiB limit. */
  readonly maxPostBytes?: number;
}

export const HTTP_STREAM_WINDOW = 16 * 1024;
