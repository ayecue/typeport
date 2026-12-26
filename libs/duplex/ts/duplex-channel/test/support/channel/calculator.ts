import { FrameKind } from '@typeport/duplex-core/wire';

import * as client from '../../calculator.client.generated.js';
import * as provider from '../../calculator.provider.generated.js';
import { createProgress } from '../channel.js';
import { encodeBody, type TestFrame, writeToHex } from '../frames.js';

export function createProgressFrame(index: number): TestFrame {
  return {
    kind: FrameKind.Message,
    typeId: provider.Progress.id,
    id: undefined,
    body: encodeBody(createProgress(`notification ${index}`))
  };
}

export function createCreditFrame(count: number): TestFrame {
  return { kind: FrameKind.ResponseCredit, id: 0, count };
}

export function createItemFrame(item: number): TestFrame {
  return { kind: FrameKind.ResponseItem, id: 0, body: writeToHex((writer) => writer.writeU32(item)) };
}

export function createSumFrame(id: number): TestFrame {
  return { kind: FrameKind.Message, typeId: client.Sum.id, id, body: encodeBody(new client.Sum()) };
}

export function createTermFrame(id: number, term: bigint): TestFrame {
  return { kind: FrameKind.MessageItem, id, body: writeToHex((writer) => client.Sum.writeMessageItem(writer, term)) };
}

export function createEndFrame(id: number): TestFrame {
  return { kind: FrameKind.MessageEnd, id, body: '' };
}
