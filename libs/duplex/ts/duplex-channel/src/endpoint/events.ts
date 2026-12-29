import { Emitter, type Callback, type Disposable } from '@typeport/emitter';

import type { ErrorCode } from '@typeport/duplex-core';
import type { Health } from '../session/health.js';
import type { ConnectionState, ConnectionStateKind } from '../connection/state.js';

type StateHook<State, Kind> = Callback<[Extract<State, { readonly kind: Kind }>]>;
type StateEmitterRecord<State> = { [Kind in ConnectionStateKind]?: Emitter<StateHook<State, Kind>> };

export class ChannelEmitter<State extends ConnectionState = ConnectionState> {
  readonly closeEvent: Promise<ErrorCode>;
  readonly #stateEmitters: StateEmitterRecord<State> = {};
  #healthEmitter: Emitter<Callback<[Health]>> | undefined;
  readonly #unpublishedStates: ConnectionState[] = [];
  readonly #unpublishedHealth: Health[] = [];
  #isPublishing = false;
  #isPublishingHealth = false;
  #resolveCloseEvent!: (reason: ErrorCode) => void;

  constructor() {
    this.closeEvent = new Promise((resolve) => (this.#resolveCloseEvent = resolve));
  }

  subscribeState<Kind extends ConnectionStateKind>(kind: Kind, hook: StateHook<State, Kind>): Disposable {
    const emitter: Emitter<StateHook<State, Kind>> = this.#stateEmitters[kind] ?? new Emitter();

    this.#stateEmitters[kind] = emitter as StateEmitterRecord<State>[Kind];

    return emitter.emitter.addDisposable(hook);
  }

  subscribeHealth(hook: Callback<[Health]>): Disposable {
    return (this.#healthEmitter ??= new Emitter()).emitter.addDisposable(hook);
  }

  /**
   * Publishes one state at a time. A listener can cause further transitions, which are published once every listener was
   * notified. An initial or active state that was replaced meanwhile is skipped.
   */
  publishState(state: ConnectionState, connection: { isCurrent(state: ConnectionState): boolean }): void {
    this.#unpublishedStates.push(state);
    if (this.#isPublishing) return;
    this.#isPublishing = true;
    try {
      for (let next = this.#unpublishedStates.shift(); next !== undefined; next = this.#unpublishedStates.shift())
        if (next.reason !== undefined || connection.isCurrent(next)) this.#emitState(next);
    } finally {
      this.#isPublishing = false;
    }
  }

  #emitState(state: ConnectionState): void {
    const emitter = this.#stateEmitters[state.kind] as Emitter<Callback<[ConnectionState]>> | undefined;

    emitter?.emit(state);
  }

  clearHealth(): void {
    this.#unpublishedHealth.length = 0;
  }

  /** A listener can change the health again, which is published once every listener was notified. */
  publishHealth(health: Health): void {
    const emitter = this.#healthEmitter;

    if (emitter === undefined) return;
    this.#unpublishedHealth.push(health);
    if (this.#isPublishingHealth) return;
    this.#isPublishingHealth = true;
    try {
      for (let next = this.#unpublishedHealth.shift(); next !== undefined; next = this.#unpublishedHealth.shift())
        emitter.emit(next);
    } finally {
      this.#isPublishingHealth = false;
    }
  }

  resolveClose(reason: ErrorCode): void {
    this.#resolveCloseEvent(reason);
  }
}
