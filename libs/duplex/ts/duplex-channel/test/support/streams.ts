import { type ChannelOptions, type IncomingStream, type NextHandler, type ResponseWriter } from '../../src/index.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Phase } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { MemoryLink, NO_CHECKS } from '@typeport/duplex-test-support/harness/channel';

export class Counter extends provider.CalculatorRouter {
  readonly sentItems: unknown[] = [];

  override async handleCount(
    message: provider.Count,
    stream: ResponseWriter<Phase, number>,
    _next: NextHandler<bigint>
  ): Promise<bigint> {
    stream.start(Phase.Active);
    for (let number = 1; number <= message.to; number++) {
      try {
        await stream.send(number);
      } catch (error) {
        this.sentItems.push(error);
        throw error;
      }

      this.sentItems.push(number);
    }

    return BigInt((message.to * (message.to + 1)) / 2);
  }

  override async handleSum(_message: provider.Sum, terms: IncomingStream<void, bigint>): Promise<bigint> {
    let sum = 0n;

    for await (const term of terms) sum += term;

    return sum;
  }
}

export class BatchCounter extends provider.CalculatorRouter {
  override async handleCount(
    message: provider.Count,
    stream: ResponseWriter<Phase, number>,
    _next: NextHandler<bigint>
  ): Promise<bigint> {
    stream.start(Phase.Active);
    await stream.sendAll(Array.from({ length: message.to }, (_, index) => index + 1));

    return BigInt((message.to * (message.to + 1)) / 2);
  }
}

export async function exchange(link: MemoryLink): Promise<void> {
  for (let round = 0; round < 6; round++) {
    link.deliver();
    await new Promise((resolve) => setTimeout(resolve, 0));
  }
}

export const WINDOW = 32;

export const STREAM_OPTIONS: ChannelOptions = { ...NO_CHECKS, streamWindow: WINDOW };

export async function createConnectedChannels() {
  const link = new MemoryLink();
  const user = new client.UserChannel(link.clientTransport, STREAM_OPTIONS);
  const counter = new Counter();
  const calculator = new provider.CalculatorChannel(link.providerTransport, {
    ...STREAM_OPTIONS,
    routers: [counter]
  });

  await exchange(link);

  return { link, user, calculator, counter };
}
