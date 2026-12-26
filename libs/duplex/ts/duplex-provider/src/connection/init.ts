import { ConnectionStateKind, type ConnectionInit } from '@typeport/duplex-channel';
import { FrameKind, type OpeningScope, type SessionScope } from '@typeport/duplex-channel/endpoint';

const LISTENING_ID = 0;

export class ProviderInit {
  #waitingToListen: OpeningScope | undefined;

  get hasPendingOutput(): boolean {
    return this.#waitingToListen !== undefined;
  }

  createInitialState(): ConnectionInit {
    return { kind: ConnectionStateKind.Init, id: LISTENING_ID, reason: undefined };
  }

  start(scope: OpeningScope): void {
    // An early refusal keeps the single handshake slot until it commits.
    if (scope.pendingControl?.kind === FrameKind.Refuse) {
      this.#waitingToListen = scope;

      return;
    }

    scope.postControl({ kind: FrameKind.Listen });
  }

  deferListen(scope: OpeningScope | SessionScope): void {
    // The refusal can arrive while Listen itself awaits its first writer turn.
    if (scope.session !== undefined || scope.pendingControl?.kind !== FrameKind.Listen) return;
    this.#waitingToListen = scope;
  }

  isWaiting(scope: OpeningScope | SessionScope): boolean {
    return this.#waitingToListen === scope;
  }

  takePendingScope(): OpeningScope | undefined {
    const scope = this.#waitingToListen;

    this.clear();

    return scope;
  }

  clear(): void {
    this.#waitingToListen = undefined;
  }
}
