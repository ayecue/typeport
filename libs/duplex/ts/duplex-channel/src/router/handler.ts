import type { Inbound, PeerOf, Protocol, Reply } from '@typeport/duplex-core';

import type { RouteContext } from './context.js';

declare const ROUTER_PROTOCOL: unique symbol;

export type NextHandler<Output> = () => Promise<Output>;

export type RouteResult<M> = Reply<M> | Promise<Reply<M>>;

export abstract class Router<P extends Protocol, L extends PeerOf<P>> {
  declare readonly [ROUTER_PROTOCOL]?: [P, L];
  abstract route<M extends Inbound<P, L>>(
    typeId: number,
    message: M,
    next: NextHandler<Reply<M>>,
    context: RouteContext
  ): RouteResult<M>;
}

export type MessageRouter<P extends Protocol, L extends PeerOf<P>> = Router<P, L> & { routeHandshake?: never };
