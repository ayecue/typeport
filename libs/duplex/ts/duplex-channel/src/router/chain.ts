import { ErrorCode, type Inbound, type PeerOf, type Protocol, type Reply } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';

import type { RouteContext } from './context.js';
import type { MessageRouter, RouteResult, Router } from './handler.js';

const IGNORE = (): void => undefined;

export class RouterChain<P extends Protocol, L extends PeerOf<P>> {
  #routers: readonly Router<P, L>[] = [];

  add(routers: readonly MessageRouter<P, L>[]): void {
    for (const router of routers) {
      if (typeof router?.route !== 'function') throw new TypeError('message routers must implement route');
      if ('routeHandshake' in router && (router as { routeHandshake?: unknown }).routeHandshake !== undefined)
        throw new TypeError('handshake handlers must be configured on the provider options, not as message routers');
    }

    this.#routers = [...this.#routers, ...routers];
  }

  route<M extends Inbound<P, L>>(typeId: number, message: M, context: RouteContext): RouteResult<M> {
    return this.#route(this.#routers, 0, typeId, message, context);
  }

  notify(typeId: number, message: Inbound<P, L>, context: RouteContext): void {
    let routeResult: unknown;

    try {
      routeResult = this.#notify(this.#routers, 0, typeId, message, context);
    } catch {
      return;
    }

    if (typeof (routeResult as PromiseLike<unknown> | undefined)?.then !== 'function') return;
    (routeResult as PromiseLike<unknown>).then(undefined, IGNORE);
  }

  #route<M extends Inbound<P, L>>(
    routers: readonly Router<P, L>[],
    index: number,
    typeId: number,
    message: M,
    context: RouteContext
  ): RouteResult<M> {
    const router = routers[index];

    if (router === undefined) throw ChannelError.reject(ErrorCode.UnhandledMessage);

    return router.route(
      typeId,
      message,
      () => RouterChain.#toPromise(() => this.#route(routers, index + 1, typeId, message, context)),
      context
    );
  }

  #notify<M extends Inbound<P, L>>(
    routers: readonly Router<P, L>[],
    index: number,
    typeId: number,
    message: M,
    context: RouteContext
  ): RouteResult<M> {
    const router = routers[index];

    // Notifications have no replies, so an unrouted notification is discarded without a response.
    if (router === undefined) return undefined as Reply<M>;

    return router.route(
      typeId,
      message,
      () => RouterChain.#toPromise(() => this.#notify(routers, index + 1, typeId, message, context)),
      context
    );
  }

  static #toPromise<T>(run: () => T | Promise<T>): Promise<T> {
    try {
      return Promise.resolve(run());
    } catch (error) {
      return Promise.reject(error);
    }
  }
}
