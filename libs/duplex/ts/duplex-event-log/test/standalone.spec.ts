import { ErrorCode, Role } from '@typeport/duplex-core';
import { expect, it } from 'vitest';

import { Collector } from '../../test/support/collector.mjs';
import { createStandaloneLog } from './support/standalone.js';

it('should_keep_a_log_that_belongs_to_no_transport_until_it_ends', async () => {
  const collector = new Collector();
  const { log, reader } = createStandaloneLog(64);

  log.createRoute('calculator', Role.Client).recordSessionEnded(ErrorCode.ClosedChannel);
  await collector.collect();
  expect(reader.read().map(({ kind }) => kind)).toEqual(['sessionEnded']);
  expect(reader.isDetached).toBe(false);
  expect(reader.isEnded).toBe(false);

  log.beginEnd(ErrorCode.ClosedChannel, undefined);
  log.finishEnd();
  expect(reader.read().map(({ kind }) => kind)).toEqual(['transportEnded']);
  expect(reader.isEnded).toBe(true);
  expect(reader.isDetached).toBe(false);
});
