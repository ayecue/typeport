import { Role } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';

import { FailingScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
import { ack, MemoryDriver, NO_CHECKS, NO_CONNECTION } from '@typeport/duplex-test-support/harness/channel';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

export const MEMBER_CHANNEL = 3380555570;

export function createClient(driver = new MemoryDriver()) {
  const scheduler = new FailingScheduler();
  const transport = startTransport(driver, { scheduler });
  const user = new client.UserChannel(transport, NO_CHECKS);

  scheduler.drainDeferred();
  driver.deliver(Role.Client, NO_CONNECTION, ack());
  scheduler.drainDeferred();
  driver.take();

  return { driver, scheduler, transport, user };
}

export function createMember(transport: Transport): member.MemberChannel {
  return new member.MemberChannel(transport, {
    ...NO_CHECKS,
    open: new member.Credentials({ user: 'ada', token: 't0k' })
  });
}
