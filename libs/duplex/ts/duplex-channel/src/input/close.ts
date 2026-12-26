import type { ErrorCode } from '@typeport/duplex-core';
import type { CloseControl, DispatchAccess } from '@typeport/duplex-transport/endpoint';

import type { Connection } from '../connection/lifecycle.js';
import { CloseWork } from '../dispatch/work/close.js';
import type { IncomingFlowTable } from '../flows/inbound/table.js';

/** Delays the peer's Close until the work received before it is done. */
export class RemoteClose {
  readonly #connection: Connection;
  readonly #clearFragments: () => void;
  readonly #flows: IncomingFlowTable;
  readonly #dispatch: DispatchAccess;
  #close: CloseControl | undefined;

  constructor(connection: Connection, clearFragments: () => void, flows: IncomingFlowTable, dispatch: DispatchAccess) {
    this.#connection = connection;
    this.#clearFragments = clearFragments;
    this.#flows = flows;
    this.#dispatch = dispatch;
  }

  get isPending(): boolean {
    return this.#close !== undefined;
  }

  get reason(): ErrorCode | undefined {
    return this.#close?.reason;
  }

  /** Returns false if no earlier work is queued, so the Close applies immediately. */
  tryDefer(close: CloseControl, connection: number | undefined): boolean {
    if (connection === undefined || connection !== this.#connection.activeId || !this.#dispatch.hasQueuedWork)
      return false;
    this.#close = close;
    this.#clearFragments();
    for (const flow of this.#flows.drain()) flow.end(close.reason);
    this.#dispatch.enqueue(new CloseWork(this, close, connection));
    this.#dispatch.resumeDispatch();

    return true;
  }

  apply(close: CloseControl, connection: number): void {
    if (this.#close !== close) return;

    const next = this.#connection.takeDeferredControl();

    this.#connection.handleControl(close, connection);
    if (next === undefined) return;
    this.#connection.handleControl(next, undefined);
  }

  clear(): void {
    this.#close = undefined;
  }
}
