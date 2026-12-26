import { vi } from 'vitest';

import type { MessageListener, MessageTarget } from '../../src/index.js';

export class TestTarget implements MessageTarget {
  readonly listeners = new Set<MessageListener>();
  readonly postMessage = vi.fn<(message: unknown, transfer?: Transferable[]) => void>();
  readonly start = vi.fn<() => void>();

  addEventListener(_type: 'message', listener: MessageListener): void {
    this.listeners.add(listener);
  }

  removeEventListener(_type: 'message', listener: MessageListener): void {
    this.listeners.delete(listener);
  }

  dispatch(data: unknown, ports?: readonly MessagePort[]): void {
    for (const listener of [...this.listeners]) listener({ data, ports });
  }
}
