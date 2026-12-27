import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { CalculatorChannel } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { CHANNEL_OPTIONS, TRANSPORT_OPTIONS } from './peers.js';

export class TrackedTransport {
  readonly driver = new MemoryDriver();
  readonly transport = startTransport(this.driver, TRANSPORT_OPTIONS);
  readonly reader = getTransportMetrics(this.transport)!;

  constructor() {
    new CalculatorChannel(this.transport, CHANNEL_OPTIONS);
  }
}
