import type { Role } from '@typeport/duplex-core';

import type { Transport } from './connection.js';
import type { TransportDispatch } from './dispatch/transport.js';
import type { Endpoint, EndpointLifetime } from './endpoint/table.js';
import type { TransportEventSink } from './monitoring/events.js';
import type { TransportObserver } from './monitoring/transport.js';
import type { TransportWriter } from './output/writer.js';
import type { Scheduler } from './scheduler/contract.js';
import type { TransportSecurity } from './security/session.js';

export interface EndpointAttachment {
  publish(): void;
  reject(onStart: () => void): void;
  start(): void;
  detach(): void;
}

export interface TransportContext {
  readonly transport: Transport;
  readonly isStarted: () => boolean;
  readonly scheduler: Scheduler;
  readonly writer: TransportWriter;
  readonly dispatch: TransportDispatch;
  readonly security: TransportSecurity;
  readonly reserve: (
    channel: number,
    role: Role,
    endpoint: Endpoint,
    lifetime?: EndpointLifetime
  ) => EndpointAttachment;
  readonly metrics: TransportObserver | undefined;
  readonly log: TransportEventSink | undefined;
}

/** Gives registrations the services of a transport. No package entry point may export this. */
export class ContextRegistry {
  static readonly #contexts = new WeakMap<Transport, TransportContext>();

  static register(context: TransportContext): void {
    ContextRegistry.#contexts.set(context.transport, context);
  }

  static get(transport: Transport): TransportContext {
    const context = ContextRegistry.#contexts.get(transport);

    if (context === undefined) throw new TypeError('Expected a prepared transport');

    return context;
  }
}
