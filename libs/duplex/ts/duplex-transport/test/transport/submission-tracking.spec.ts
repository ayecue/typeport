import { describe, afterEach, expect, it, vi } from 'vitest';

import { ContextRegistry } from '../../src/context.js';
import { Hub } from '../../src/hub/runtime.js';
import { Bundle, Transport } from '../../src/index.js';
import { defineObservation } from '../../src/monitoring/observation.js';
import { MemoryDriver } from '../support/drivers.js';
import { ROUTE } from '../support/egress.js';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';

describe('submission tracking', () => {
  afterEach(() => vi.restoreAllMocks());

  it.each([
    ['skip submission error tracking when monitoring is disabled', false, true, 0],
    ['skip submission error tracking for a driver that reports no failures', true, false, 0],
    ['track submission errors of a monitored driver', true, true, 1]
  ])('should %s', (_name, isMonitored, reportsFailures, submissions) => {
    const driver = new MemoryDriver();
    const scheduler = new TurnScheduler();
    const logger = defineObservation('events', () => ({
      createRoute: vi.fn(),
      beginEnd: vi.fn(),
      finishEnd: vi.fn()
    }));

    vi.spyOn(driver, 'reportsSubmissionFailures', 'get').mockReturnValue(reportsFailures);

    const beginSubmission = vi.spyOn(Hub.current, 'beginSubmission');
    const endSubmission = vi.spyOn(Hub.current, 'endSubmission');
    const owner = Transport.prepare(driver, { scheduler, ...(isMonitored ? { logger } : {}) });
    const { writer } = ContextRegistry.get(owner.transport);

    owner.start();
    writer.begin(ROUTE, Bundle.COMMON, 0).writeRawFrame(0, Uint8Array.of(1));
    writer.commit();
    scheduler.drainDeferred();
    expect(driver.postedBatches).toHaveLength(1);
    expect(beginSubmission).toHaveBeenCalledTimes(submissions);
    expect(endSubmission).toHaveBeenCalledTimes(submissions);
    owner.dispose();
  });
});
