import { HandshakeState } from '@typeport/duplex-transport';
import { vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import type { IncomingStream } from '../../src/index.js';
import type { ConnectionListener, ControlHost } from '../../src/connection/state.js';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as vault from '@typeport/duplex-test-support/fixtures/vault.provider';
import { NO_CONNECTION, open } from '@typeport/duplex-test-support/harness/channel';
import { encode } from '@typeport/duplex-test-support/harness/frames';

export class ConfirmingUserRouter extends client.UserRouter {
  readonly questions: string[] = [];

  override async handleConfirm(message: client.Confirm): Promise<boolean> {
    this.questions.push(message.question);

    return message.question.endsWith('?');
  }
}

export class ReverseSumRouter extends provider.CalculatorRouter {
  constructor(private readonly calculator: provider.CalculatorChannel) {
    super();
  }

  override async handleSum(_message: provider.Sum, items: IncomingStream<undefined, bigint>): Promise<bigint> {
    let total = 0n;

    for await (const term of items) {
      const ok = await this.calculator.send(new provider.Confirm({ question: `accept ${term}?` }));

      if (!ok) continue;
      total += term;
    }

    await items.end();

    return total;
  }
}

export function createConnectionMocks() {
  const listener: ConnectionListener = {
    handleControlOut: vi.fn(),
    handleConnect: vi.fn(),
    handleEnd: vi.fn(),
    handleClose: vi.fn(),
    handleEndBegin: vi.fn(),
    handleEndFinish: vi.fn(),
    getHandshakeState: () => HandshakeState.InFlight,
    handleEnter: vi.fn(),
    handleHealth: vi.fn()
  };
  const controls: ControlHost = {
    hasCapacity: true,
    requestCapacity: vi.fn(),
    createRandomBytes: () => new Uint8Array(16).fill(1),
    pendingHandshake: undefined,
    cancelHandshake: vi.fn(),
    defer: (task) => task(),
    tryCommitControl: (_control, _connection, transition) => {
      transition.apply();

      return true;
    }
  };

  return { listener, controls };
}

export function createVaultOpenBatch(id: number): Uint8Array {
  return encode({
    channel: vault.Vault.channelId,
    from: Role.Client,
    connection: NO_CONNECTION,
    frames: [
      {
        kind: FrameKind.Open,
        id,
        core: vault.Vault.core,
        protocol: vault.Vault.version,
        fingerprint: vault.Vault.versions[vault.Vault.version.minor]!.fingerprint,
        payload: new Uint8Array(0)
      }
    ]
  });
}

export function createCalculatorOpenBatch(id: number): Uint8Array {
  return encode({
    channel: provider.Calculation.channelId,
    from: Role.Client,
    connection: NO_CONNECTION,
    frames: [open(id)]
  });
}

export class RecordingKeeperRouter extends vault.KeeperRouter {
  readonly requests: string[] = [];

  override handleReveal(message: vault.Reveal): string {
    this.requests.push(message.name);

    return `secret:${message.name}`;
  }
}
