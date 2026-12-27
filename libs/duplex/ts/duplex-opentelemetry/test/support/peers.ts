import type { ChannelOptions } from '@typeport/duplex-channel';
import { LogLevel, createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { collectChannelMetrics, getChannelMetrics } from '@typeport/duplex-metrics-channel';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import type { TransportOptions } from '@typeport/duplex-transport';
import { onTestFinished } from 'vitest';
import { UserChannel } from '../../../duplex-channel/test/calculator.client.generated.js';
import { CalculatorChannel } from '../../../duplex-channel/test/calculator.provider.generated.js';
import { NO_CHECKS, UntrackedPortDriver } from '../../../duplex-channel/test/support/channel.js';
import { startTransport } from '../../../duplex-channel/test/support/transport.js';
import { Calculator } from './calculator.js';

export const CHANNEL_OPTIONS: ChannelOptions = { ...NO_CHECKS, metrics: collectChannelMetrics };
export const TRANSPORT_OPTIONS: TransportOptions = {
  metrics: collectTransportMetrics,
  logger: createEventLog({ level: LogLevel.Information })
};

export class Peers {
  readonly #ports = new MessageChannel();
  readonly #client = new UntrackedPortDriver(this.#ports.port1);
  readonly #provider = new UntrackedPortDriver(this.#ports.port2);
  readonly user;
  readonly clientMetrics;
  readonly providerMetrics;
  readonly userMetrics;
  readonly calculatorMetrics;
  readonly logReader;

  constructor() {
    onTestFinished(this.disconnect);

    const client = startTransport(this.#client, TRANSPORT_OPTIONS);
    const provider = startTransport(this.#provider, TRANSPORT_OPTIONS);
    const calculator = new CalculatorChannel(provider, { ...CHANNEL_OPTIONS, routers: [new Calculator()] });

    this.user = new UserChannel(client, CHANNEL_OPTIONS);
    this.clientMetrics = getTransportMetrics(client)!;
    this.providerMetrics = getTransportMetrics(provider)!;
    this.userMetrics = getChannelMetrics(this.user)!;
    this.calculatorMetrics = getChannelMetrics(calculator)!;
    this.logReader = takeLogReader(client)!;
  }

  readonly disconnect = (): void => {
    this.#client.disconnect();
    this.#provider.disconnect();
    this.#ports.port1.close();
    this.#ports.port2.close();
  };
}
