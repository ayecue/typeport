import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import type { NextHandler } from '@typeport/duplex-channel';

export interface OpenHandler<Open, Ack> {
  routeOpen(open: Open, next: NextHandler<Ack>): Ack | Promise<Ack>;
}

export class OpenHandlerChain {
  readonly #handlers: readonly OpenHandler<unknown, unknown>[];

  constructor(handlers: readonly OpenHandler<unknown, unknown>[] = []) {
    this.#handlers = [...handlers];
    for (const handler of this.#handlers) {
      if (typeof handler?.routeOpen !== 'function') throw new TypeError('opening handlers must implement routeOpen');
    }
  }

  routeOpen(open: unknown): Promise<unknown> {
    return this.#routeAt(0, open);
  }

  #routeAt(index: number, open: unknown): Promise<unknown> {
    const handler = this.#handlers[index];

    if (handler === undefined) return Promise.reject(ChannelError.reject(ErrorCode.UnhandledMessage));

    return OpenHandlerChain.#toPromise(() => handler.routeOpen(open, () => this.#routeAt(index + 1, open)));
  }

  static #toPromise<T>(run: () => T | Promise<T>): Promise<T> {
    try {
      return Promise.resolve(run());
    } catch (error) {
      return Promise.reject(error);
    }
  }
}
