import { ClientWorkerDriver, type NodeWorkerLike, type WorkerLike } from '@typeport/duplex-client-driver-worker';
import { ErrorCode } from '@typeport/duplex-core';

import { Echo, PageChannel, Shout } from '../../../duplex-transport-worker/test/support/echo.client.generated.js';
import { ProviderWorkerDriver } from '../../src/index.js';
import { CRASH, NO_CHECKS, serveEcho } from './service.js';

export interface WorkerReport {
  readonly early: string;
  readonly late: string;
  readonly largeLength: number;
  readonly fromWorker: readonly string[];
  readonly crash: string | undefined;
}

const LARGE_LENGTH = 60_000;

/** Runs the same steps on a page and in Node. */
export async function exerciseWorker(worker: WorkerLike | NodeWorkerLike): Promise<WorkerReport> {
  const { port1, port2 } = new MessageChannel();
  const local = ProviderWorkerDriver.adopt(port1);
  const recorder = serveEcho(local.transport);

  local.start();

  const host = ClientWorkerDriver.connect(
    worker,
    { echo: (transport) => new PageChannel(transport, NO_CHECKS) },
    { ports: [{ channelId: Echo.channelId, port: port2 }] }
  );
  const { echo } = host.channels;
  const shout = (text: string): Promise<string> => echo.send(new Shout({ text }));

  try {
    const early = await shout('early');
    const late = await shout('late');
    const large = await shout('x'.repeat(LARGE_LENGTH));

    while (recorder.texts.length === 0) await new Promise((resolve) => setTimeout(resolve, 1));
    await shout(CRASH).catch(() => {});

    const reason = await host.closeEvent;

    return {
      early,
      late,
      largeLength: large.length,
      fromWorker: recorder.texts,
      crash: ErrorCode[reason]
    };
  } finally {
    host.close();
    local.dispose();
    port1.close();
  }
}

export const EXPECTED_REPORT: WorkerReport = {
  early: 'early',
  late: 'late',
  largeLength: LARGE_LENGTH,
  fromWorker: ['from the worker'],
  crash: 'Panic'
};
