import { FrameKind } from '../../src/definition.generated.js';
import * as client from '../calculator.client.generated.js';
import { createProgress } from './channel.js';
import { encodeBody, writeToHex, type TestFrame } from './frames.js';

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
