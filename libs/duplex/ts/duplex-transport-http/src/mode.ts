import { BATCHES_CONTENT_TYPE, EVENTS_CONTENT_TYPE } from './headers/request.js';

export type Downstream = 'long-poll' | 'events' | 'stream';

export interface DownstreamMode {
  readonly transport: string;
  /** Appended to the base path for GET requests. */
  readonly suffix: string;
  readonly contentType: string;
}

export const DOWNSTREAM_MODES: Readonly<Record<Downstream, DownstreamMode>> = {
  'long-poll': { transport: 'http', suffix: '', contentType: BATCHES_CONTENT_TYPE },
  events: { transport: 'sse', suffix: '/events', contentType: EVENTS_CONTENT_TYPE },
  stream: { transport: 'http_stream', suffix: '/stream', contentType: BATCHES_CONTENT_TYPE }
};

export const HTTP_STREAM_WINDOW = 16 * 1024;
