import type { MessageTarget } from '../../port/target.js';
import type { WorkerEventType, WorkerLike } from './target.js';

/** A worker on the current thread. Its code takes `scope` in place of the global scope of a worker. */
export class LocalWorker implements WorkerLike {
  readonly scope: MessageTarget;
  readonly #port: MessagePort;
  readonly #scopePort: MessagePort;
  readonly #events = new EventTarget();

  constructor() {
    const { port1, port2 } = new MessageChannel();

    this.#port = port1;
    this.#scopePort = port2;
    this.scope = port2;
  }

  postMessage(message: unknown, transfer: Transferable[] = []): void {
    this.#port.postMessage(message, transfer);
  }

  addEventListener(type: WorkerEventType, listener: (event: Event) => void): void {
    this.#resolveTarget(type).addEventListener(type, listener);
    if (type === 'error') return;
    this.#port.start();
  }

  removeEventListener(type: WorkerEventType, listener: (event: Event) => void): void {
    this.#resolveTarget(type).removeEventListener(type, listener);
  }

  /** Reports a failure of the code behind `scope`, as an uncaught error does in a worker. */
  fail(): void {
    this.#events.dispatchEvent(new Event('error'));
  }

  terminate(): void {
    this.#port.close();
    this.#scopePort.close();
  }

  #resolveTarget(type: WorkerEventType): EventTarget {
    return type === 'error' ? this.#events : this.#port;
  }
}
