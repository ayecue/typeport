import { BATCHES_CONTENT_TYPE, EVENTS_CONTENT_TYPE } from './headers/request.js';

export enum Downstream {
  LongPoll,
  Events,
  Stream
}

export interface DownstreamMode {
  readonly transport: string;
  /** Appended to the base path for GET requests. */
  readonly suffix: string;
  readonly contentType: string;
}

export const DOWNSTREAM_MODES: Readonly<Record<Downstream, DownstreamMode>> = {
  [Downstream.LongPoll]: { transport: 'http', suffix: '', contentType: BATCHES_CONTENT_TYPE },
  [Downstream.Events]: { transport: 'sse', suffix: '/events', contentType: EVENTS_CONTENT_TYPE },
  [Downstream.Stream]: { transport: 'http_stream', suffix: '/stream', contentType: BATCHES_CONTENT_TYPE }
};

export const HTTP_STREAM_WINDOW = 16 * 1024;
