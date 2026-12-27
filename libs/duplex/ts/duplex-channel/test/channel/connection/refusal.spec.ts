import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ConnectionStateKind } from '../../../src/index.js';
import { ErrorCode } from '@typeport/duplex-core';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
import {
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { LoginProvider } from '../../support/login-provider.js';

describe('connection refusal', () => {
  beforeEach(zeroRandomValues);

  afterEach(restoreMocksAndTimers);

  describe('a refusal that awaits capacity', () => {
    it('should refuse duplicate Opens once', async () => {
      const provider = await LoginProvider.create(1);
      const open = LoginProvider.createOpen(7);

      provider.blocksDenials = true;
      await provider.receiveOpen(open);
      await provider.receiveOpen(open);
      expect(provider.takeFrames()).toEqual([]);
      await provider.resume();
      expect(provider.takeFrames()).toMatchObject([{ kind: FrameKind.Refuse, id: 7, reason: ErrorCode.Denial }]);
      expect(provider.doorman.connectCount).toBe(1);
      expect(provider.service.connection).toBeUndefined();

      await provider.receiveOpen(open);
      expect(provider.takeFrames()).toMatchObject([{ kind: FrameKind.Ack, id: 7 }]);
      provider.driver.disconnect();
    });

    it('should keep first refusal reason on duplicate Open', async () => {
      const provider = await LoginProvider.create();
      const open = LoginProvider.createOpen(7);

      provider.block();
      await provider.receiveOpen({ ...open, fingerprint: open.fingerprint + 1 });
      await provider.receiveOpen(open);
      await provider.resume();
      expect(provider.takeFrames()).toMatchObject([
        { kind: FrameKind.Refuse, id: 7, reason: ErrorCode.VersionMismatch }
      ]);
      expect(provider.doorman.connectCount).toBe(0);
      provider.driver.disconnect();
    });

    it('should still accept another open', async () => {
      const provider = await LoginProvider.create(1);

      provider.blocksDenials = true;
      await provider.receiveOpen(LoginProvider.createOpen(7));
      await provider.receiveOpen(LoginProvider.createOpen(8));
      await provider.resume();
      expect(provider.takeFrames()).toMatchObject([
        { kind: FrameKind.Refuse, id: 7 },
        { kind: FrameKind.Ack, id: 8 }
      ]);
      expect(provider.service.connection).toBeDefined();
      provider.driver.disconnect();
    });

    it('should give a client one outcome', async () => {
      const provider = await LoginProvider.create(1);
      const driver = new MemoryDriver();
      const credentials = new member.Credentials({ user: 'ada', token: 't0k' });
      const client = new member.MemberChannel(startTransport(driver), { ...NO_CHECKS, open: credentials });

      await settle();

      const [openBatch] = driver.postedBatches.splice(0);

      provider.blocksDenials = true;
      for (let attempt = 0; attempt < 2; attempt++) {
        provider.driver.dispatch(openBatch!.slice());
        await waitForSettlement();
      }

      await provider.resume();
      for (const batch of provider.driver.postedBatches.splice(0)) driver.dispatch(batch);
      await waitForSettlement();
      expect(client.state.kind).toBe(ConnectionStateKind.Failure);
      expect(client.closeReason).toBe(ErrorCode.Denial);
      // Another outcome would leave the provider with a connection that no client uses.
      expect(provider.service.connection).toBeUndefined();
      provider.driver.disconnect();
    });
  });

  it('should not refuse the open whose handler decides', async () => {
    const provider = await LoginProvider.create();
    const open = LoginProvider.createOpen(7);
    const fingerprint = open.fingerprint + 1;

    provider.dispatchOpen(open);
    provider.dispatchOpen({ ...open, fingerprint });
    provider.dispatchOpen({ ...LoginProvider.createOpen(8), fingerprint });
    await waitForSettlement();
    expect(provider.takeFrames()).toMatchObject([
      { kind: FrameKind.Refuse, id: 8, reason: ErrorCode.VersionMismatch },
      { kind: FrameKind.Ack, id: 7 }
    ]);
    provider.driver.disconnect();
  });

  describe('an entropy source that fails', () => {
    it.each([{ isBlocked: false }, { isBlocked: true }])(
      'should refuse the open and accept the next (blocked: $isBlocked)',
      async ({ isBlocked }) => {
        const provider = await LoginProvider.create();
        const open = LoginProvider.createOpen(7);

        provider.failEntropyOnce();
        if (isBlocked) provider.block();
        await provider.receiveOpen(open);
        await provider.resume();
        expect(provider.takeFrames()).toMatchObject([
          { kind: FrameKind.Refuse, id: 7, reason: ErrorCode.HandlerFailure }
        ]);
        expect(provider.service.connection).toBeUndefined();
        expect(provider.service.closeReason).toBeUndefined();
        expect(provider.driver.isOpen).toBe(true);

        await provider.receiveOpen(open);
        expect(provider.takeFrames()).toMatchObject([{ kind: FrameKind.Ack, id: 7 }]);
        expect(provider.doorman.connectCount).toBe(2);
        provider.driver.disconnect();
      }
    );

    it('should keep the reason of a denial', async () => {
      const provider = await LoginProvider.create(1);

      provider.failEntropyOnce();
      await provider.receiveOpen(LoginProvider.createOpen(7));
      expect(provider.takeFrames()).toMatchObject([{ kind: FrameKind.Refuse, id: 7, reason: ErrorCode.Denial }]);
      provider.driver.disconnect();
    });
  });

  it('should ignore a failed entropy source after disconnect', async () => {
    const provider = await LoginProvider.create();

    provider.failEntropyOnce(() => provider.driver.disconnect());
    await provider.receiveOpen(LoginProvider.createOpen(7));
    expect(provider.takeFrames()).toEqual([]);
    expect(provider.service.closeReason).toBe(ErrorCode.ConnectionLoss);
  });
});
