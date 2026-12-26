import { clientWorkerAttachment } from '@typeport/duplex-client-driver-worker';
import type { Transport } from '@typeport/duplex-transport';

import { PageChannel, Shout } from '../../../duplex-transport-worker/test/support/echo.client.generated.js';
import {
  WorkerChannel,
  WorkerRouter,
  type Shout as Request
} from '../../../duplex-transport-worker/test/support/echo.provider.generated.js';
import { providerWorkerAttachment, WorkerBootstrap, type MessageTarget } from '../../src/index.js';

export const NO_CHECKS = { healthCheck: false } as const;

export const CRASH = 'crash';

export class Recorder extends WorkerRouter {
  readonly texts: string[] = [];

  override handleShout({ text }: Request): string {
    this.texts.push(text);
    // An error of a handler only fails its request.
    if (text === CRASH)
      setTimeout(() => {
        throw new Error('the worker crashed');
      });

    return text;
  }
}

export function serveEcho(transport: Transport): Recorder {
  const recorder = new Recorder();

  new WorkerChannel(transport, { ...NO_CHECKS, routers: [recorder] });

  return recorder;
}

/** Serves the main port, and is the client of the host on every other port. */
export function runWorker(target: MessageTarget): void {
  void WorkerBootstrap.accept(target, (ports) => {
    serveEcho(ports.claimMain([providerWorkerAttachment]));
    for (const channelId of ports.channelIds) {
      const channel = new PageChannel(ports.claimChannel(channelId, [clientWorkerAttachment]), NO_CHECKS);

      void channel.send(new Shout({ text: 'from the worker' }));
    }
  });
}
