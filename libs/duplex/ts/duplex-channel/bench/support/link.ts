import { Driver, Submission, Transport, type Receiver } from '@typeport/duplex-transport';
import type { ChannelOptions } from '../../src/index.js';
import * as client from '../../test/calculator.client.generated.js';
import * as provider from '../../test/calculator.provider.generated.js';

class LinkDriver extends Driver {
  readonly transport = 'memory';
  peer: LinkDriver | undefined;
  receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.receiver = receiver;

    return () => {
      this.receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    const peer = this.peer;

    queueMicrotask(() => peer?.receiver?.receive(batch));

    return Submission.UNTRACKED;
  }
}

const NO_CHECKS = { healthCheck: false } as const;

export async function createConnectedPair(...routers: provider.CalculatorRouter[]) {
  return createPairWithOptions(NO_CHECKS, ...routers);
}

export async function createPairWithOptions(options: ChannelOptions, ...routers: provider.CalculatorRouter[]) {
  const userDriver = new LinkDriver();
  const calculatorDriver = new LinkDriver();

  userDriver.peer = calculatorDriver;
  calculatorDriver.peer = userDriver;

  const service = Transport.prepare(calculatorDriver);
  const clientOwner = Transport.prepare(userDriver);
  const calculator = new provider.CalculatorChannel(service.transport, { ...options, routers });
  const user = new client.UserChannel(clientOwner.transport, options);

  await new Promise<void>((resolve) => {
    user.subscribeAck(() => resolve());
    service.start();
    clientOwner.start();
  });

  return { user, calculator };
}
