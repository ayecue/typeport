import { Worker } from 'node:worker_threads';

import type { NodeWorkerLike } from '@typeport/duplex-client-driver-worker';
import { ClientProcess, type ProcessHost } from '@typeport/duplex-client-driver-worker/process';
import { onTestFinished } from 'vitest';

import { PageChannel } from '../../../duplex-transport-worker/test/support/echo.client.generated.js';
import type { NodeBundle } from './bundle.js';
import { NO_CHECKS } from './service.js';

export function startThread(bundle: NodeBundle): Worker & NodeWorkerLike {
  return new Worker(bundle.resolve('thread')) as Worker & NodeWorkerLike;
}

export function startChild(bundle: NodeBundle, ...flags: string[]): ProcessHost {
  return ClientProcess.spawn({ program: process.execPath, args: [bundle.resolve('child'), ...flags] });
}

export function openChannel(host: ProcessHost): PageChannel {
  onTestFinished(() => host.dispose());

  const channel = new PageChannel(host.transport, NO_CHECKS);

  host.start();

  return channel;
}
