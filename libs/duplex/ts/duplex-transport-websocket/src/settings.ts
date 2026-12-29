import type { TransportOptions } from '@typeport/duplex-transport';

import type { WebSocketOptions } from './limits.js';

const TRANSPORT_KEYS = Object.keys({
  security: true,
  scheduler: true,
  metrics: true,
  logger: true,
  orderedStrategy: true
} satisfies Record<keyof TransportOptions, true>);
const CONNECTION_KEYS = ['maxPayload', 'maxPendingBytes', 'transport'];

type MisplacedOptions = { readonly [Key in keyof TransportOptions]?: never };

export interface WebSocketConnectionOptions extends WebSocketOptions, MisplacedOptions {
  readonly transport?: TransportOptions;
}

export class TransportSettings {
  /** Copies the transport options. A misplaced key throws, because ignoring one could result in an unsecured connection. */
  static read(options: WebSocketConnectionOptions): TransportOptions {
    TransportSettings.#rejectKeys('options', options, TRANSPORT_KEYS);

    const { transport = {} } = options;

    TransportSettings.#rejectKeys('options.transport', transport, CONNECTION_KEYS);

    const { security, scheduler, metrics, logger, orderedStrategy } = transport;

    return Object.freeze({ security, scheduler, metrics, logger, orderedStrategy });
  }

  static #rejectKeys(name: string, options: object, keys: readonly string[]): void {
    if (typeof options !== 'object' || options === null) throw new TypeError(`Expected ${name} to be an object`);
    for (const key of keys)
      if (Reflect.get(options, key) !== undefined) throw new TypeError(`Unexpected ${key} in ${name}`);
  }
}
