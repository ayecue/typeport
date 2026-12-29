import { EventEmitter } from 'node:events';

import { vi } from 'vitest';

import type { NodeWorkerLike } from '../../src/index.js';

export class FakeThread extends EventEmitter implements NodeWorkerLike {
  threadId = 1;
  readonly postMessage = vi.fn<(message: unknown, transfer?: Transferable[]) => void>();
  readonly terminate = vi.fn(async () => 0);
}
