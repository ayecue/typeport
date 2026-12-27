import { validateHeaderValue } from 'node:http';

import type { Transport, TransportOptions } from '@typeport/duplex-transport';
import { DOWNSTREAM_MODES, type Downstream } from '@typeport/duplex-transport-http';

const MEBIBYTE = 1024 * 1024;
const MAX_TIMER_DELAY = 2 ** 31 - 1;

/** The application handles of one transport. The provider disposes them after the transport ends. */
export interface ConnectionScope {
  dispose(): void;
}

export interface HttpOptions {
  readonly downstream: Downstream;
  /**
   * Attaches the channels of a new transport before it receives its first batch. An exception refuses the transport
   * with status 503 and is reported through `handleError` with the `HttpHandler` as its context.
   */
  readonly configure: (transport: Transport) => ConnectionScope | void;
  /** Apply to every transport. `security` creates a session for each. */
  readonly transport?: TransportOptions;
  /** Defaults to `/duplex`. */
  readonly path?: string;
  /** Milliseconds until an idle long poll returns. Defaults to 25 seconds. */
  readonly pollTimeout?: number;
  /** Milliseconds without a request or open stream after which a transport ends. Defaults to 60 seconds. */
  readonly idleTimeout?: number;
  /** Milliseconds between heartbeats of an idle stream. Defaults to 15 seconds. */
  readonly heartbeat?: number;
  /** Value of `access-control-allow-origin`. Without it, pages of other origins have no access. */
  readonly allowOrigin?: string;
  /** Seconds, 600 by default. `null` uses the default of the browser. */
  readonly preflightMaxAge?: number | null;
  /** Bytes of one POST body. Defaults to 16 MiB. */
  readonly maxBody?: number;
  /**
   * Bytes retained until the client acknowledges them, including sequences and length prefixes. A larger record ends
   * the transport with `Overload`. Defaults to 16 MiB.
   */
  readonly maxBacklog?: number;
  /** Defaults to 4096. */
  readonly maxTransports?: number;
}

export class HttpSettings {
  readonly downstream: Downstream;
  readonly configure: HttpOptions['configure'];
  readonly transport: TransportOptions | undefined;
  readonly path: string;
  readonly pollTimeout: number;
  readonly idleTimeout: number;
  readonly heartbeat: number;
  readonly allowOrigin: string | undefined;
  readonly preflightMaxAge: number | null;
  readonly maxBody: number;
  readonly maxBacklog: number;
  readonly maxTransports: number;

  constructor(options: HttpOptions) {
    if (!(typeof options.downstream === 'number' && Object.hasOwn(DOWNSTREAM_MODES, options.downstream)))
      throw new TypeError(`unknown downstream mode "${options.downstream}"`);
    if (typeof options.configure !== 'function') throw new TypeError('configure must be a function');

    this.downstream = options.downstream;
    this.configure = options.configure;
    this.transport = options.transport;
    this.path = HttpSettings.#readPath(options.path ?? '/duplex');
    this.pollTimeout = HttpSettings.#readNumber('pollTimeout', options.pollTimeout ?? 25_000, 0, MAX_TIMER_DELAY);
    this.idleTimeout = HttpSettings.#readNumber('idleTimeout', options.idleTimeout ?? 60_000, 0, Infinity);
    this.heartbeat = HttpSettings.#readNumber('heartbeat', options.heartbeat ?? 15_000, 1, MAX_TIMER_DELAY);
    this.allowOrigin = options.allowOrigin;
    if (this.allowOrigin !== undefined) validateHeaderValue('access-control-allow-origin', this.allowOrigin);

    const maxAge = options.preflightMaxAge === undefined ? 600 : options.preflightMaxAge;

    this.preflightMaxAge = maxAge === null ? null : HttpSettings.#readSize('preflightMaxAge', maxAge, 0);
    this.maxBody = HttpSettings.#readSize('maxBody', options.maxBody ?? 16 * MEBIBYTE);
    this.maxBacklog = HttpSettings.#readSize('maxBacklog', options.maxBacklog ?? 16 * MEBIBYTE);
    this.maxTransports = HttpSettings.#readSize('maxTransports', options.maxTransports ?? 4096);
  }

  static #readPath(path: string): string {
    if (!/^\/[\x21\x22\x24-\x3e\x40-\x7e]*$/.test(path)) throw new TypeError(`invalid HTTP path "${path}"`);

    return path;
  }

  static #readNumber(name: string, value: number, min: number, max: number): number {
    if (!(value >= min && value <= max)) throw new RangeError(`${name} must be from ${min} to ${max}`);

    return value;
  }

  static #readSize(name: string, value: number, min = 1): number {
    if (!Number.isSafeInteger(value) || value < min) throw new RangeError(`${name} must be an integer from ${min}`);

    return value;
  }
}
