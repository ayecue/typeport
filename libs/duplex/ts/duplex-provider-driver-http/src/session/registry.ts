import { Transport, type PreparedTransport } from '@typeport/duplex-transport';
import { TransportId } from '@typeport/duplex-transport-http';
import { handleError } from '@typeport/handle-error';

import { HttpDriver } from '../driver.js';
import type { ConnectionScope, HttpSettings } from '../options.js';
import { Session } from '../session.js';

const SWEEP_INTERVAL = 1_000;

export interface OpenSession {
  readonly id: string;
  readonly session: Session;
}

export class SessionRegistry {
  readonly #settings: HttpSettings;
  readonly #errorContext: unknown;
  readonly #sessions = new Map<string, Session>();
  #sweep: NodeJS.Timeout | undefined;
  #isClosed = false;

  constructor(settings: HttpSettings, errorContext: unknown) {
    this.#settings = settings;
    this.#errorContext = errorContext;
  }

  get size(): number {
    return this.#sessions.size;
  }

  find(id: string): Session | undefined {
    return this.#sessions.get(id);
  }

  /** Returns `undefined` if the provider can't accept another transport. */
  open(): OpenSession | undefined {
    if (this.#isClosed || this.#sessions.size >= this.#settings.maxTransports) return undefined;

    let id = TransportId.createRandom();

    while (this.#sessions.has(id)) id = TransportId.createRandom();

    const session = new Session(this.#settings.maxBacklog, this.#errorContext, () => this.#remove(id));

    // Counts toward the limit while the application configures the transport.
    this.#sessions.set(id, session);
    if (!this.#start(session)) {
      session.disconnect();

      return undefined;
    }

    this.#sweep ??= setInterval(() => this.#clearExpiredDisconnections(), SWEEP_INTERVAL).unref();

    return { id, session };
  }

  close(): void {
    this.#isClosed = true;
    for (const session of [...this.#sessions.values()]) session.disconnect();
  }

  #start(session: Session): boolean {
    let owner: PreparedTransport | undefined;

    try {
      const driver = new HttpDriver(session, this.#settings.downstream);

      owner = Transport.prepare(driver, this.#settings.transport);
      session.retain(this.#readScope(this.#settings.configure(owner.transport)));
      if (this.#isClosed || session.isEnded) {
        owner.dispose();

        return false;
      }

      owner.start();

      return !session.isEnded;
    } catch (error) {
      owner?.dispose();
      handleError(error, this.#errorContext);

      return false;
    }
  }

  #remove(id: string): void {
    this.#sessions.delete(id);
    if (this.#sessions.size > 0) return;
    clearInterval(this.#sweep);
    this.#sweep = undefined;
  }

  #clearExpiredDisconnections(): void {
    for (const session of [...this.#sessions.values()])
      if (session.isExpired(this.#settings.idleTimeout)) session.disconnect();
  }

  /** An asynchronous function would attach its channels after the first batch. */
  #readScope(scope: ConnectionScope | void): ConnectionScope | undefined {
    if (scope === undefined) return undefined;
    if (typeof scope?.dispose === 'function') return scope;
    // The TypeError already reports a rejected asynchronous function, but its scope can still arrive.
    void Promise.resolve(scope as unknown)
      .then(
        (late) => (late as ConnectionScope | undefined)?.dispose?.(),
        () => {}
      )
      .catch((error: unknown) => handleError(error, this.#errorContext));
    throw new TypeError('configure must synchronously return a scope with a dispose method, or nothing');
  }
}
