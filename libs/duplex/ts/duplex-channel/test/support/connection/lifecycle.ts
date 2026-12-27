import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { vi } from 'vitest';

import { ConnectionStateKind } from '../../../src/connection/state.js';
import type { CalculatorChannel, Progress } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  CONNECTION,
  logFrame,
  type MemoryDriver,
  NO_CONNECTION,
  open
} from '@typeport/duplex-test-support/harness/channel';
import { encodeBody } from '@typeport/duplex-test-support/harness/frames';

export const PEER_CLOSE = Object.freeze({ kind: FrameKind.Close, reason: ErrorCode.Denial });
export const FAILURE = Object.freeze({ kind: ConnectionStateKind.Failure, reason: ErrorCode.MalformedMessage });

export function recordEvents(
  calculator: Pick<CalculatorChannel, 'subscribeHandshake' | 'subscribeAck' | 'subscribeClose'>
): string[] {
  const events: string[] = [];

  calculator.subscribeHandshake(() => events.push('handshake'));
  calculator.subscribeAck(() => events.push('ack'));
  calculator.subscribeClose(({ reason }) => events.push(`close:${ErrorCode[reason]}`));

  return events;
}

export function deliverOpen(driver: MemoryDriver, id: number): void {
  driver.deliver(Role.Provider, NO_CONNECTION, open(id));
}

export function countMessages(driver: MemoryDriver, message: Progress): { connection: number; count: number }[] {
  const body = encodeBody(message);

  return driver.take().flatMap(({ connection, frames }) => {
    const count = frames.filter((frame) => frame.kind === FrameKind.Message && frame.body === body).length;

    return count === 0 ? [] : [{ connection, count }];
  });
}

/** Runs user code once while the next write checks the capacity of the driver. */
export function interruptCapacityCheck(driver: MemoryDriver, interrupt: () => void): void {
  vi.spyOn(driver, 'getQueuedBytes').mockImplementationOnce(() => {
    interrupt();

    return driver.queuedBytes;
  });
}

/** Ends the session with a Denial, then the next one or the transport for another reason. */
export function endAndReplaceSession(driver: MemoryDriver, next: string): void {
  driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
  if (next === 'disconnect') return driver.disconnect();
  deliverOpen(driver, 8);
  driver.deliver(Role.Provider, CONNECTION, logFrame('first'), logFrame('second'), {
    kind: FrameKind.Close,
    reason: ErrorCode.Overload
  });
}
