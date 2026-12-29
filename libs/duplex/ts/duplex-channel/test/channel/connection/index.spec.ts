import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { VersionConflict } from '@typeport/duplex-client';
import { ConnectionStateKind } from '../../../src/connection/state.js';
import { FrameKind } from '@typeport/duplex-core/wire';
import { CORE, ErrorCode, Role, type VersionNumber } from '@typeport/duplex-core';
import { Calculation, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as legacy from '@typeport/duplex-test-support/fixtures/legacy.provider';
import { Session } from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { encode } from '@typeport/duplex-test-support/harness/frames';
import { Directory, createLoginPair } from '../../support/login.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('the handshake', () => {
  it('should refuse unhandled member opens', async () => {
    const { client } = createLoginPair('ada', 't0k');
    const reason = await client.closeEvent;

    expect(reason).toBe(ErrorCode.UnhandledMessage);
    expect(client.state.kind === ConnectionStateKind.Failure ? client.state.refusal : undefined).toBeUndefined();
  });

  it('should report handler failure when the open router throws', async () => {
    const { client } = createLoginPair(
      'ada',
      't0k',
      [
        {
          routeHandshake(): Session {
            throw new Error('broken');
          }
        }
      ],
      [new Directory()]
    );
    const reason = await client.closeEvent;

    expect(reason).toBe(ErrorCode.HandlerFailure);
  });

  it('should await deferred open acceptance', async () => {
    let accept: (session: Session) => void = () => undefined;

    const { client } = createLoginPair(
      'ada',
      't0k',
      [
        {
          routeHandshake(): Promise<Session> {
            return new Promise((resolve) => (accept = resolve));
          }
        }
      ],
      [new Directory()]
    );

    await waitForSettlement();

    const before = client.connection;

    accept(new Session({ greeting: 'later' }));
    await waitForSettlement();
    expect(before).toBeUndefined();
    expect(client.state.kind === ConnectionStateKind.Active ? client.state.ack.greeting : undefined).toBe('later');
  });
});

describe('versions', () => {
  it('should refuse unsupported client versions', async () => {
    const driver = new MemoryDriver();

    new legacy.ServerChannel(startTransport(driver), NO_CHECKS);
    await settle();
    driver.take();

    const protocol = { major: 1, minor: 0 };

    driver.dispatch(
      encode({
        channel: legacy.Legacy.channelId,
        from: Role.Client,
        connection: 0,
        frames: [
          {
            kind: FrameKind.Open,
            id: 9,
            core: CORE,
            protocol,
            fingerprint: legacy.Legacy.versions[0].fingerprint,
            payload: new Uint8Array(0)
          }
        ]
      })
    );
    await settle();
    expect(driver.take().flatMap((batch) => batch.frames)).toEqual([
      {
        kind: FrameKind.Refuse,
        id: 9,
        reason: ErrorCode.UnsupportedVersion,
        core: CORE,
        protocol: legacy.Legacy.version,
        majors: [1],
        payload: new Uint8Array(0)
      }
    ]);
  });

  it('should identify which peer to update on version refusal', async () => {
    const cases: [ErrorCode, VersionNumber, number[]][] = [
      [ErrorCode.VersionMismatch, { major: 0, minor: 4 }, [0]],
      [ErrorCode.VersionMismatch, { major: 2, minor: 0 }, [2]],
      [ErrorCode.UnsupportedVersion, { major: 1, minor: 3 }, [1]],
      [ErrorCode.VersionMismatch, { major: 1, minor: 1 }, [1]]
    ];
    const refusals: [VersionConflict | undefined, string][] = [];

    for (const [reason, protocol, majors] of cases) {
      const driver = new MemoryDriver();
      const client = new UserChannel(startTransport(driver), NO_CHECKS);

      await settle();

      const open = driver
        .take()
        .flatMap((batch) => batch.frames)
        .find((frame) => frame.kind === FrameKind.Open);

      driver.dispatch(
        encode({
          channel: Calculation.channelId,
          from: Role.Provider,
          connection: 0,
          frames: [
            {
              kind: FrameKind.Refuse,
              id: open?.kind === FrameKind.Open ? open.id : 0,
              reason,
              core: CORE,
              protocol,
              majors,
              payload: new Uint8Array(0)
            }
          ]
        })
      );
      await settle();

      const refusal = client.state.kind === ConnectionStateKind.Failure ? client.state.versionRefusal : undefined;

      refusals.push([refusal?.conflict, String(refusal)]);
    }

    expect(refusals).toEqual([
      [
        VersionConflict.OlderProvider,
        'The provider is at version 0.4 which does not satisfy the client requirement of 1.x. Please update the provider.'
      ],
      [
        VersionConflict.NewerProvider,
        'The provider is at version 2.0 which does not satisfy the client requirement of 1.x. Please update the client.'
      ],
      [
        VersionConflict.NewerProvider,
        'The provider is at version 1.3 which does not satisfy the client requirement of 1.1. Please update the client.'
      ],
      [
        VersionConflict.DefinitionDifference,
        'The provider and the client are both at version 1.1 but their definitions differ; rebuild one of them.'
      ]
    ]);
  });
});
