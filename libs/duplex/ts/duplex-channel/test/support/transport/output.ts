import { Role } from '@typeport/duplex-core';
import type { Transport, TransportOptions } from '@typeport/duplex-transport';
import { EndpointRegistration } from '@typeport/duplex-transport/endpoint';
import { defineObservation, type TransportGaugeSource } from '@typeport/duplex-transport/observation';
import { vi, type Mock } from 'vitest';

import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  ack,
  CHANNEL,
  MemoryDriver,
  NO_CHECKS,
  NO_CONNECTION,
  settle
} from '@typeport/duplex-test-support/harness/channel';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

const PROBE = { channel: 'probe', channelId: CHANNEL + 2 };

export async function connectClient(options: TransportOptions) {
  const driver = new MemoryDriver();
  const transport = startTransport(driver, options);
  const user = new client.UserChannel(transport, NO_CHECKS);

  driver.deliver(Role.Client, NO_CONNECTION, ack());
  await settle();
  driver.take();

  return { driver, transport, user };
}

/** Sends the output that the driver accepts now. `drain` flushes synchronously, so the wait can end at once. */
export function flushOutput(transport: Transport): void {
  const cancellation = new AbortController();
  const drain = transport.drain(cancellation.signal);

  cancellation.abort();
  void drain.catch((error: unknown) => {
    if (error !== cancellation.signal.reason) throw error;
  });
}

export function hasOutputCapacity(transport: Transport): boolean {
  const registration = new EndpointRegistration(transport, PROBE, Role.Provider);

  registration.attach({ receive() {}, close: registration.detach, handleDisconnect: registration.detach });
  try {
    return registration.writer.hasCapacity;
  } finally {
    registration.detach();
  }
}

/** Attaches an endpoint that waits for its turn to write and counts the turns it gets. */
export function attachWaitingEndpoint(transport: Transport) {
  const registration = new EndpointRegistration(transport, PROBE, Role.Provider);
  const resumeWrites: Mock<() => void> = vi.fn();

  registration.attach({
    receive() {},
    close: registration.detach,
    handleDisconnect: registration.detach,
    needsCapacity: () => true,
    resumeWrites
  });
  registration.writer.requestCapacity();

  return resumeWrites;
}

/** Reads live gauges even after the transport ends. A metrics reader keeps those from the start of the teardown. */
export function createGaugeReader() {
  let source: TransportGaugeSource | undefined;
  const metrics = defineObservation('transport', (_owner: object, gauges: TransportGaugeSource) => {
    source = gauges;

    return {
      observeDriverBytes() {},
      recordReceival() {},
      recordSubmit() {},
      recordCompletion() {},
      recordSubmissionFailure() {},
      recordInvalidBatch() {},
      recordMalformedSlice() {},
      recordUnroutedSlice() {},
      recordCapacityRequest() {},
      recordReadPause() {},
      beginEnd() {},
      finishEnd() {}
    };
  });

  return { metrics, readGauges: () => source!.readGauges() };
}
