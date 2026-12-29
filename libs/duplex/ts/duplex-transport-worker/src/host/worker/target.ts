export type WorkerEventType = keyof WorkerEventMap;

type ThreadEvent = 'error' | 'exit';

export interface WorkerLike {
  postMessage(message: unknown, transfer?: Transferable[]): void;
  addEventListener(type: WorkerEventType, listener: (event: Event) => void): void;
  removeEventListener(type: WorkerEventType, listener: (event: Event) => void): void;
  terminate(): void;
}

/** A `Worker` of `node:worker_threads`, which emits events instead of dispatching them. */
export interface NodeWorkerLike {
  /** -1 after the exit. Node then drops a message without transferring its ports. */
  readonly threadId: number;
  postMessage(message: unknown, transfer?: Transferable[]): void;
  on(event: ThreadEvent, listener: () => void): unknown;
  off(event: ThreadEvent, listener: () => void): unknown;
  terminate(): Promise<unknown>;
}
