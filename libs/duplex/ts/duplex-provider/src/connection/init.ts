import { ConnectionStateKind, type ConnectionInit } from '@typeport/duplex-channel';
import { FrameKind, type HandshakeScope, type SessionScope } from '@typeport/duplex-channel/endpoint';

const INIT_ID = 0;

export class ProviderInit {
  #pendingScope: HandshakeScope | undefined;

  get hasPendingOutput(): boolean {
    return this.#pendingScope !== undefined;
  }

  createInitialState(): ConnectionInit {
    return { kind: ConnectionStateKind.Init, id: INIT_ID, reason: undefined };
  }

  start(scope: HandshakeScope): void {
    // An early refusal retains the single handshake slot until it commits.
    if (scope.pendingControl?.kind === FrameKind.Refuse) {
      this.#pendingScope = scope;

      return;
    }

    scope.postControl({ kind: FrameKind.Listen });
  }

  deferListen(scope: HandshakeScope | SessionScope): void {
    // The refusal can arrive while Listen itself awaits its first writer turn.
    if (scope.session !== undefined || scope.pendingControl?.kind !== FrameKind.Listen) return;
    this.#pendingScope = scope;
  }

  isWaiting(scope: HandshakeScope | SessionScope): boolean {
    return this.#pendingScope === scope;
  }

  takePendingScope(): HandshakeScope | undefined {
    const scope = this.#pendingScope;

    this.clear();

    return scope;
  }

  clear(): void {
    this.#pendingScope = undefined;
  }
}
