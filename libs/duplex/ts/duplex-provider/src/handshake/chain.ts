import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import type { NextHandler } from '@typeport/duplex-channel';

export interface HandshakeHandler<Open, Ack> {
  routeHandshake(open: Open, next: NextHandler<Ack>): Ack | Promise<Ack>;
}

export class HandshakeHandlerChain {
  readonly #handlers: readonly HandshakeHandler<unknown, unknown>[];

  constructor(handlers: readonly HandshakeHandler<unknown, unknown>[] = []) {
    this.#handlers = [...handlers];
    for (const handler of this.#handlers) {
      if (typeof handler?.routeHandshake !== 'function')
        throw new TypeError('handshake handlers must implement routeHandshake');
    }
  }

  routeHandshake(open: unknown): Promise<unknown> {
    return this.#routeAt(0, open);
  }

  #routeAt(index: number, open: unknown): Promise<unknown> {
    const handler = this.#handlers[index];

    if (handler === undefined) return Promise.reject(ChannelError.reject(ErrorCode.UnhandledMessage));

    return HandshakeHandlerChain.#toPromise(() => handler.routeHandshake(open, () => this.#routeAt(index + 1, open)));
  }

  static #toPromise<T>(run: () => T | Promise<T>): Promise<T> {
    try {
      return Promise.resolve(run());
    } catch (error) {
      return Promise.reject(error);
    }
  }
}
