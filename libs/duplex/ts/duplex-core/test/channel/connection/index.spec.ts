import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { ConnectionStateKind } from '../../../src/channel/connection/state.js';
import { FrameKind } from '../../../src/definition.generated.js';
import { CORE, ErrorCode, Role, VersionConflict, type VersionNumber } from '../../../src/index.js';
import { Calculation, UserChannel } from '../../calculator.client.generated.js';
import * as legacy from '../../legacy.provider.generated.js';
import * as member from '../../login.client.generated.js';
import { Session } from '../../login.provider.generated.js';
import {
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '../../support/channel.js';
import { encode } from '../../support/frames.js';
import { Directory, createLoginPair } from '../../support/login.js';

beforeEach(zeroRandomValues);

afterEach(restoreMocksAndTimers);

describe('the handshake', () => {
  it('should refuse a member no router accepts or denies as unhandled', async () => {
    const { client } = createLoginPair('ada', 't0k');
    const reason = await client.closeEvent;

    expect(reason).toBe(ErrorCode.UnhandledMessage);
    expect(client.state.kind === ConnectionStateKind.Failure ? client.state.refusal : undefined).toBeUndefined();
  });

  it('should refuse a member as its handler failed when `handleOpen` throws otherwise', async () => {
    class BrokenDirectory extends Directory {
      override handleConnect(): Session {
        throw new Error('broken');
      }
    }

    const { client } = createLoginPair('ada', 't0k', new BrokenDirectory());
    const reason = await client.closeEvent;

    expect(reason).toBe(ErrorCode.HandlerFailure);
  });

  it('should wait for an open settled later', async () => {
    let accept: (session: Session) => void = () => undefined;

    class DeferredDirectory extends Directory {
      override handleConnect(): Promise<Session> {
        return new Promise((resolve) => (accept = resolve));
      }
    }

    const { client } = createLoginPair('ada', 't0k', new DeferredDirectory());

    await waitForSettlement();

    const before = client.connection;

    accept(new Session({ greeting: 'later' }));
    await waitForSettlement();
    expect(before).toBeUndefined();
    expect(
      client.state.kind === ConnectionStateKind.Active ? (client.state.ack as member.Session).greeting : undefined
    ).toBe('later');
  });
});

describe('versions', () => {
  it('should refuse a client of an unsupported version', async () => {
    const driver = new MemoryDriver();

    new legacy.ServerChannel(driver, NO_CHECKS);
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

  it('should report which side to update when the provider refuses the client version', async () => {
    const cases: [ErrorCode, VersionNumber, number[]][] = [
      [ErrorCode.VersionMismatch, { major: 0, minor: 4 }, [0]],
      [ErrorCode.VersionMismatch, { major: 2, minor: 0 }, [2]],
      [ErrorCode.UnsupportedVersion, { major: 1, minor: 3 }, [1]],
      [ErrorCode.VersionMismatch, { major: 1, minor: 1 }, [1]]
    ];
    const refusals: [VersionConflict | undefined, string][] = [];

    for (const [reason, protocol, majors] of cases) {
      const driver = new MemoryDriver();
      const client = new UserChannel(driver, NO_CHECKS);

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
