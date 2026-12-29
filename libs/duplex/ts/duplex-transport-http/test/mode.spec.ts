import { Downstream } from '../src/mode.js';
import { describe, expect, it } from 'vitest';

import { BATCHES_CONTENT_TYPE, DOWNSTREAM_MODES, EVENTS_CONTENT_TYPE, HTTP_STREAM_WINDOW } from '../src/index.js';

describe('DOWNSTREAM_MODES', () => {
  it('should define transport names suffixes and content types per downstream kind', () => {
    expect(DOWNSTREAM_MODES).toEqual({
      [Downstream.LongPoll]: { transport: 'http', suffix: '', contentType: BATCHES_CONTENT_TYPE },
      [Downstream.Events]: { transport: 'sse', suffix: '/events', contentType: EVENTS_CONTENT_TYPE },
      [Downstream.Stream]: { transport: 'http_stream', suffix: '/stream', contentType: BATCHES_CONTENT_TYPE }
    });
    expect(new Set(Object.values(DOWNSTREAM_MODES).map((mode) => mode.transport)).size).toBe(3);
    expect(new Set(Object.values(DOWNSTREAM_MODES).map((mode) => mode.suffix)).size).toBe(3);
    expect(HTTP_STREAM_WINDOW).toBe(16 * 1024);
  });
});
