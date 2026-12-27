import { LogEventKind } from '../src/event.js';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { Collector } from '@typeport/duplex-test-support/collector';
import { createStandaloneLog } from './support/standalone.js';

describe('standalone event log', () => {
  it('should keep a log that belongs to no transport until it ends', async () => {
    const collector = new Collector();
    const { log, reader } = createStandaloneLog(64);

    log.createRoute('calculator', Role.Client).recordSessionEnd(ErrorCode.ClosedChannel);
    await collector.collect();
    expect(reader.read().map(({ kind }) => kind)).toEqual([LogEventKind.SessionEnd]);
    expect(reader.isDetached).toBe(false);
    expect(reader.isEnded).toBe(false);

    log.beginEnd(ErrorCode.ClosedChannel, undefined);
    log.finishEnd();
    expect(reader.read().map(({ kind }) => kind)).toEqual([LogEventKind.TransportEnd]);
    expect(reader.isEnded).toBe(true);
    expect(reader.isDetached).toBe(false);
  });
});
