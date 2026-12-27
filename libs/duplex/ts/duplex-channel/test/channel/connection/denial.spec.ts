import { describe, afterEach, beforeEach, expect, it } from 'vitest';

import { ConnectionStateKind } from '../../../src/index.js';
import { ErrorCode } from '@typeport/duplex-core';
import { Credentials, Denial, MemberChannel } from '@typeport/duplex-test-support/fixtures/login.client';
import * as service from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  NO_CHECKS,
  restoreMocksAndTimers,
  UntrackedPortDriver,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { denialCases } from '../../support/connection/denial.js';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

describe('connection denial', () => {
  beforeEach(zeroRandomValues);

  afterEach(restoreMocksAndTimers);

  it.each(denialCases())('should distinguish a denial from other errors ($name)', async ({ handlers, reason }) => {
    const { port1, port2 } = new MessageChannel();
    const provider = new service.ServiceChannel(startTransport(new UntrackedPortDriver(port2)), {
      ...NO_CHECKS,
      handshakeHandlers: handlers
    });
    const member = new MemberChannel(startTransport(new UntrackedPortDriver(port1)), {
      ...NO_CHECKS,
      open: new Credentials({ user: 'ada', token: 'wrong' })
    });

    await expect(member.closeEvent).resolves.toBe(reason);
    await waitForSettlement();
    expect(member.state).toMatchObject({
      kind: ConnectionStateKind.Failure,
      reason,
      refusal: reason === ErrorCode.Denial ? Denial.WrongToken : undefined
    });
    expect(provider.state.kind).toBe(ConnectionStateKind.Init);
    provider.close();
  });
});
