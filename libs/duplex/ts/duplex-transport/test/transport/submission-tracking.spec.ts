import { afterEach, expect, it, vi } from 'vitest';

import { ContextRegistry } from '../../src/context.js';
import { Hub } from '../../src/hub/runtime.js';
import { Bundle, Transport } from '../../src/index.js';
import { defineObservation } from '../../src/monitoring/observation.js';
import { MemoryDriver } from '../support/drivers.js';
import { ROUTE } from '../support/egress.js';
import { TurnScheduler } from '../support/scheduler.js';

afterEach(() => vi.restoreAllMocks());

it.each([
  ['skip_submission_error_tracking_when_monitoring_is_disabled', false, true, 0],
  ['skip_submission_error_tracking_for_a_driver_that_reports_no_failures', true, false, 0],
  ['track_submission_errors_of_a_monitored_driver', true, true, 1]
])('should_%s', (_name, isMonitored, reportsFailures, submissions) => {
  const driver = new MemoryDriver();
  const scheduler = new TurnScheduler();
  const logging = defineObservation('events', () => ({
    createRoute: vi.fn(),
    beginEnd: vi.fn(),
    finishEnd: vi.fn()
  }));

  vi.spyOn(driver, 'reportsSubmissionFailures', 'get').mockReturnValue(reportsFailures);

  const beginSubmission = vi.spyOn(Hub.current, 'beginSubmission');
  const endSubmission = vi.spyOn(Hub.current, 'endSubmission');
  const owner = Transport.prepare(driver, { scheduler, ...(isMonitored ? { logging } : {}) });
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
