import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ConnectionStateKind } from '../../../src/connection/state.js';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind, type AttemptScope, type HandshakeInput } from '../../../src/endpoint/index.js';
import {
  CONNECTION,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { AttemptFixture } from '../../support/connection/attempt.js';
import { RoleFixture } from '../../support/recording-role.js';

describe('connection attempts', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  describe('an attempt that ends during the capacity check of its ack', () => {
    it.each([
      { name: 'another open', replacementId: 2 },
      { name: 'an open with the same id', replacementId: 1 }
    ])('should leave its replacement current ($name)', async ({ replacementId }) => {
      const fixture = await AttemptFixture.create();
      const { channel } = fixture;
      const attempt = fixture.begin(1);
      let replacement: AttemptScope | undefined;

      fixture.interruptCapacityCheck(() => {
        attempt.finish(RoleFixture.createRefuse(1, ErrorCode.HandlerFailure));
        replacement = fixture.begin(replacementId);
      });

      expect(AttemptFixture.install(attempt, 1)).toBe(false);
      expect(channel.state.kind).toBe(ConnectionStateKind.Init);
      expect(attempt.isCurrent).toBe(false);
      expect(replacement?.isCurrent).toBe(true);
      expect(await fixture.takeFrameKinds()).toEqual([FrameKind.Refuse]);

      expect(AttemptFixture.install(replacement!, replacementId, CONNECTION + 1)).toBe(true);
      expect(channel.state).toMatchObject({ kind: ConnectionStateKind.Active, openId: replacementId });
      expect(channel.connection).toBe(CONNECTION + 1);
      expect(await fixture.takeFrameKinds()).toEqual([FrameKind.Ack]);
      fixture.driver.disconnect();
    });

    it('should keep the session of its replacement', async () => {
      const fixture = await AttemptFixture.create();
      const { channel } = fixture;
      const attempt = fixture.begin(1);

      fixture.interruptCapacityCheck(() => {
        attempt.finish(RoleFixture.createRefuse(1, ErrorCode.HandlerFailure));
        AttemptFixture.install(fixture.begin(2), 2, CONNECTION + 1);
      });

      expect(AttemptFixture.install(attempt, 1)).toBe(false);
      expect(channel.state).toMatchObject({ kind: ConnectionStateKind.Active, openId: 2 });
      expect(await fixture.takeFrameKinds()).toEqual([FrameKind.Refuse, FrameKind.Ack]);
      fixture.driver.disconnect();
    });

    it('should not acknowledge an open it already refused', async () => {
      const fixture = await AttemptFixture.create();
      const attempt = fixture.begin(1);

      fixture.interruptCapacityCheck(() => attempt.finish(RoleFixture.createRefuse(1, ErrorCode.HandlerFailure)));
      expect(AttemptFixture.install(attempt, 1)).toBe(false);
      expect(fixture.channel.state.kind).toBe(ConnectionStateKind.Init);
      expect(await fixture.takeFrameKinds()).toEqual([FrameKind.Refuse]);
      fixture.driver.disconnect();
    });

    it('should not acknowledge after the channel closed', async () => {
      const fixture = await AttemptFixture.create();
      const attempt = fixture.begin(1);

      fixture.interruptCapacityCheck(() => fixture.channel.close());
      expect(AttemptFixture.install(attempt, 1)).toBe(false);
      expect(fixture.channel.state).toEqual({ kind: ConnectionStateKind.End, reason: ErrorCode.ClosedChannel });
      expect(await fixture.takeFrameKinds()).toEqual([]);
      fixture.driver.disconnect();
    });
  });

  describe('an attempt that ends during another driver callback', () => {
    it('should report no capacity', async () => {
      const fixture = await AttemptFixture.create();
      const attempt = fixture.begin(1);

      fixture.interruptCapacityCheck(() => {
        attempt.finish(RoleFixture.createRefuse(1, ErrorCode.HandlerFailure));
        fixture.begin(2);
      });
      expect(attempt.hasCapacity).toBe(false);
      fixture.driver.disconnect();
    });

    it('should discard the random bytes', async () => {
      const fixture = await AttemptFixture.create();
      const attempt = fixture.begin(1);

      vi.spyOn(fixture.driver, 'createRandomBytes').mockImplementationOnce(() => {
        attempt.finish(RoleFixture.createRefuse(1, ErrorCode.HandlerFailure));

        return new Uint8Array(16);
      });
      expect(() => attempt.createRandomBytes()).toThrow();
      fixture.driver.disconnect();
    });
  });

  it('should commit the close of a session once when the driver ends it', async () => {
    const fixture = await AttemptFixture.create();
    const { channel, role } = fixture;

    AttemptFixture.install(fixture.begin(1), 1);
    role.onInput = (input: HandshakeInput) => {
      if (input.kind !== FrameKind.Open || input.scope.session === undefined) return;

      const { scope } = input;

      fixture.interruptCapacityCheck(() => scope.close(ErrorCode.ClosedChannel, false));
      scope.restart(ErrorCode.Timeout, true);
    };

    await fixture.takeFrameKinds();
    fixture.driver.deliver(Role.Provider, NO_CONNECTION, open(1));
    await settle();
    expect(role.inputs).toHaveLength(1);
    expect(channel.state).toEqual({ kind: ConnectionStateKind.End, reason: ErrorCode.ClosedChannel });
    expect(await fixture.takeFrameKinds()).toEqual([]);
    fixture.driver.disconnect();
  });
});
