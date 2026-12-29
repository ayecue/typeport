import { ErrorCode, MessageSegment, type AnyMessage } from '@typeport/duplex-core';
import { ChannelError, ChannelErrorKind } from '@typeport/duplex-transport';

import type { RequestRouter } from '../host.js';
import type { IncomingFlow } from '../flow.js';

/** Runs the routers for a request and returns their result to its flow. */
export class RequestHandler {
  static handle(flow: IncomingFlow, router: RequestRouter, message: AnyMessage): void {
    let routeResult: unknown;

    try {
      routeResult = router.route(flow.type.id, message, flow.routeContext);
    } catch (error) {
      return RequestHandler.#handleFailure(flow, error);
    }

    if (typeof (routeResult as PromiseLike<unknown> | undefined)?.then !== 'function')
      return RequestHandler.#handleReturn(flow, routeResult);
    (routeResult as PromiseLike<unknown>).then(
      (value) => RequestHandler.#handleReturn(flow, value),
      (error: unknown) => RequestHandler.#handleFailure(flow, error)
    );
  }

  static #handleReturn(flow: IncomingFlow, value: unknown): void {
    const { responseWriter } = flow.routeContext;

    if (responseWriter === undefined) return flow.handleReturn(MessageSegment.ResponseEnd, value);
    responseWriter.finish().then(
      () => flow.handleReturn(MessageSegment.ResponseEnd, value),
      (error: unknown) => RequestHandler.#handleFailure(flow, error)
    );
  }

  static #handleFailure(flow: IncomingFlow, error: unknown): void {
    if (!(error instanceof ChannelError)) return flow.handleReject(ErrorCode.HandlerFailure);
    if (error.kind === ChannelErrorKind.Failure) return flow.handleReturn(MessageSegment.Failure, error.failure);
    flow.handleReject(error.code ?? ErrorCode.HandlerFailure, error.violation);
  }
}
