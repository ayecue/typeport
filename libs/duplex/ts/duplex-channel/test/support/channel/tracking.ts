import { ErrorCode } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';

import { Event, Position } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { Location } from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { encodeBody, type TestFrame } from '@typeport/duplex-test-support/harness/frames';

export const deliveryLimits = Object.freeze({ keys: 3, bytes: 160, updateBytes: 80 });
export const manual = Object.freeze({ limits: deliveryLimits, maxAge: 100 });
export const strategyLimits = Object.freeze({ keys: 6, bytes: 320, updateBytes: 80 });
export const strategyOptions = Object.freeze({ limits: strategyLimits, maxAge: 1000 });
export const close = Object.freeze({ kind: FrameKind.Close, reason: ErrorCode.ClosedChannel });

export function createLocation(): Location {
  return new Location({ x: 0, y: 0, entityId: 1 });
}

export function frame(message: Position | Event): TestFrame {
  return {
    kind: FrameKind.Message,
    typeId: message instanceof Position ? Position.id : Event.id,
    id: undefined,
    body: encodeBody(message)
  };
}
