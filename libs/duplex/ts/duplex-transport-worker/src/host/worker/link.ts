import { Cleanup } from '../../cleanup.js';
import type { NodeWorkerLike, WorkerLike } from './target.js';

const EXITED_THREAD = -1;

export interface WorkerLinkListener {
  handleError(): void;
  handleExit(): void;
}

/** Hides the different events of browser workers and Node threads. */
export class WorkerLink {
  readonly #worker: WorkerLike | NodeWorkerLike;
  readonly #handleError: () => void;
  readonly #handleExit: () => void;
  #isAttached = false;

  constructor(worker: WorkerLike | NodeWorkerLike, listener: WorkerLinkListener) {
    this.#worker = worker;
    this.#handleError = () => listener.handleError();
    this.#handleExit = () => listener.handleExit();
  }

  static #isNodeWorker(worker: WorkerLike | NodeWorkerLike): worker is NodeWorkerLike {
    return !('addEventListener' in worker);
  }

  attach(): void {
    const worker = this.#worker;

    this.#isAttached = true;
    if (!WorkerLink.#isNodeWorker(worker)) return worker.addEventListener('error', this.#handleError);
    worker.on('error', this.#handleError);
    worker.on('exit', this.#handleExit);
  }

  detach(): void {
    if (!this.#isAttached) return;
    this.#isAttached = false;

    const worker = this.#worker;

    if (!WorkerLink.#isNodeWorker(worker)) return worker.removeEventListener('error', this.#handleError);

    const cleanup = new Cleanup();

    cleanup.run(() => worker.off('error', this.#handleError));
    cleanup.run(() => worker.off('exit', this.#handleExit));
    cleanup.throwOnFailure();
  }

  transfer(channelIds: Uint32Array, ports: readonly MessagePort[]): void {
    const worker = this.#worker;

    if (WorkerLink.#isNodeWorker(worker) && worker.threadId === EXITED_THREAD)
      throw new Error('The worker has already exited');
    worker.postMessage(channelIds, [...ports]);
  }

  terminate(): void {
    void this.#worker.terminate();
  }
}
