import { getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { CalculatorChannel } from '../../../duplex-channel/test/calculator.provider.generated.js';
import { MemoryDriver } from '../../../duplex-channel/test/support/channel.js';
import { startTransport } from '../../../duplex-channel/test/support/transport.js';
import { CHANNEL_OPTIONS, TRANSPORT_OPTIONS } from './peers.js';

export class TrackedTransport {
  readonly driver = new MemoryDriver();
  readonly transport = startTransport(this.driver, TRANSPORT_OPTIONS);
  readonly reader = getTransportMetrics(this.transport)!;

  constructor() {
    new CalculatorChannel(this.transport, CHANNEL_OPTIONS);
  }
}
