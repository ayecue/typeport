import {
  context,
  SpanStatusCode,
  trace,
  type Context,
  type Span,
  type SpanKind,
  type Tracer
} from '@opentelemetry/api';
import { ChannelError } from '@typeport/duplex-transport';
import { Names, SCOPE_NAME } from '../names.js';

const REQUEST_SPAN = `${SCOPE_NAME}.request`;
const METHOD_ATTRIBUTE = 'rpc.method';
const ERROR_TYPE_ATTRIBUTE = 'error.type';
const DECLARED_FAILURE_TYPE = 'failure';
const UNKNOWN_ERROR_TYPE = '_OTHER';

export interface RequestOptions {
  /** Message name from the protocol definition, such as `Add`. */
  readonly method: string;
  /** `CLIENT` for the peer that sends the request, `SERVER` for the peer that handles it. */
  readonly kind: SpanKind.CLIENT | SpanKind.SERVER;
  /** Defaults to the active context. */
  readonly parent?: Context;
}

class RequestSpan {
  readonly #span: Span;
  readonly #parent: Context;

  private constructor(tracer: Tracer, { method, kind, parent = context.active() }: RequestOptions) {
    this.#parent = parent;
    this.#span = tracer.startSpan(REQUEST_SPAN, { kind, attributes: { [METHOD_ATTRIBUTE]: method } }, parent);
  }

  static trace<T>(this: void, tracer: Tracer, options: RequestOptions, run: (span: Span) => T): T {
    return new RequestSpan(tracer, options).#run(run);
  }

  #run<T>(callback: (span: Span) => T): T {
    const span = this.#span;
    let result: T;

    try {
      result = context.with(trace.setSpan(this.#parent, span), callback, undefined, span);
    } catch (error) {
      this.#endWithError(error);
      throw error;
    }

    if (!(result instanceof Promise)) {
      span.end();

      return result;
    }

    try {
      result.then(
        () => span.end(),
        (error: unknown) => this.#endWithError(error)
      );
    } catch (error) {
      // A subclass can throw from `then`. The caller still receives the promise and its error.
      this.#endWithError(error);
    }

    return result;
  }

  /** Messages and stack traces of application errors can contain payloads, so only the type is recorded. */
  #endWithError(error: unknown): void {
    this.#span.setAttribute(ERROR_TYPE_ATTRIBUTE, RequestSpan.#getErrorType(error));
    this.#span.setStatus({ code: SpanStatusCode.ERROR });
    this.#span.end();
  }

  static #getErrorType(error: unknown): string {
    try {
      if (error instanceof ChannelError) {
        const code = error.code;

        return code === undefined ? DECLARED_FAILURE_TYPE : (Names.getErrorCodeName(code) ?? UNKNOWN_ERROR_TYPE);
      }

      const name: unknown = error instanceof Error ? error.name : undefined;

      return typeof name === 'string' && name ? name : UNKNOWN_ERROR_TYPE;
    } catch {
      // Properties of application errors can throw, which must not replace the original error.
      return UNKNOWN_ERROR_TYPE;
    }
  }
}

/**
 * Runs the callback in a span that ends when it returns or, for a `Promise`, when the promise settles. Other thenables
 * are returned untouched, because calling `then` can start their work a second time.
 */
export const traceRequest: <T>(tracer: Tracer, options: RequestOptions, run: (span: Span) => T) => T =
  RequestSpan.trace;
