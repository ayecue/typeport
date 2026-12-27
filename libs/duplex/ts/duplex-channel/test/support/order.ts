import { FrameKind } from '@typeport/duplex-core/wire';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { createProgress } from '@typeport/duplex-test-support/harness/channel';
import { encodeBody, writeToHex, type TestFrame } from '@typeport/duplex-test-support/harness/frames';

export function progressFrame(): TestFrame {
  const notification = createProgress();

  return { kind: FrameKind.Message, typeId: client.Progress.id, id: undefined, body: encodeBody(notification) };
}

export function addResponse(): TestFrame {
  return {
    kind: FrameKind.ResponseEnd,
    id: 0,
    body: writeToHex((writer) => client.Add.writeResponseEnd(writer, 3n))
  };
}

export function createNotificationSequence(count: number, ...last: TestFrame[]): TestFrame[] {
  const frame = progressFrame();

  return [...Array.from({ length: count }, () => frame), ...last];
}
