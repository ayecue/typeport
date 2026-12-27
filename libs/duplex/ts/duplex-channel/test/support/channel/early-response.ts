import { ErrorCode } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';

import { Add } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { NO_CHECKS } from '@typeport/duplex-test-support/harness/channel';
import type { TestFrame } from '@typeport/duplex-test-support/harness/frames';
import { addResponse } from '../order.js';

const MAX_MESSAGE = 64;

export const OVERSIZED_BODY = '00'.repeat(MAX_MESSAGE * 2);
export const OPTIONS = Object.freeze({ ...NO_CHECKS, maxMessage: MAX_MESSAGE });

export function createAdd(): Add {
  return new Add({ a: 1n, b: 2n });
}

export function earlyFrames(): { name: string; frame: TestFrame }[] {
  return [
    { name: 'start', frame: { kind: FrameKind.ResponseStart, id: 0, body: '' } },
    { name: 'item', frame: { kind: FrameKind.ResponseItem, id: 0, body: '' } },
    { name: 'end', frame: addResponse() },
    { name: 'failure', frame: { kind: FrameKind.Failure, id: 0, code: undefined, body: '' } },
    { name: 'rejection', frame: { kind: FrameKind.Failure, id: 0, code: ErrorCode.Panic, body: '' } },
    { name: 'credit', frame: { kind: FrameKind.MessageCredit, id: 0, count: 1 } },
    { name: 'oversized start', frame: { kind: FrameKind.ResponseStart, id: 0, body: OVERSIZED_BODY } },
    { name: 'oversized item', frame: { kind: FrameKind.ResponseItem, id: 0, body: OVERSIZED_BODY } },
    { name: 'oversized end', frame: { kind: FrameKind.ResponseEnd, id: 0, body: OVERSIZED_BODY } },
    { name: 'oversized failure', frame: { kind: FrameKind.Failure, id: 0, code: undefined, body: OVERSIZED_BODY } }
  ];
}
