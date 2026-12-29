import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { MessageSegment, type AnyMessage, type IMessage, HandshakeValue, type IHandshake } from '@typeport/duplex-core';

import type { BinaryHandshake } from './handshake.js';
import type { PayloadCodec } from './payload.js';

interface BinaryMessage {
  write(writer: BinaryWriter): void;
}

interface BinaryMessageType {
  read(reader: BinaryReader): AnyMessage;
  writeMessageItem?(writer: BinaryWriter, value: unknown): void;
  writeMessageEnd?(writer: BinaryWriter, value: unknown): void;
  writeResponseStart?(writer: BinaryWriter, value: unknown): void;
  writeResponseItem?(writer: BinaryWriter, value: unknown): void;
  writeResponseEnd?(writer: BinaryWriter, value: unknown): void;
  writeFailure?(writer: BinaryWriter, value: unknown): void;
  readMessageItem?(reader: BinaryReader): unknown;
  readMessageEnd?(reader: BinaryReader): unknown;
  readResponseStart?(reader: BinaryReader): unknown;
  readResponseItem?(reader: BinaryReader): unknown;
  readResponseEnd?(reader: BinaryReader): unknown;
  readFailure?(reader: BinaryReader): unknown;
}

export class BinaryPayloadCodec implements PayloadCodec {
  static readonly INSTANCE = new BinaryPayloadCodec();
  static readonly #WRITERS = {
    [HandshakeValue.Open]: 'writeOpen',
    [HandshakeValue.Ack]: 'writeAck',
    [HandshakeValue.Refusal]: 'writeRefusal'
  } as const;

  static readonly #READERS = {
    [HandshakeValue.Open]: 'readOpen',
    [HandshakeValue.Ack]: 'readAck',
    [HandshakeValue.Refusal]: 'readRefusal'
  } as const;

  encodeMessage(message: AnyMessage, frames: BinaryWriter): void {
    (message as unknown as BinaryMessage).write(frames);
  }

  decodeMessage(type: IMessage, body: BinaryReader): AnyMessage {
    return BinaryPayloadCodec.#getBinaryType(type).read(body);
  }

  encodeSegment(type: IMessage, segment: MessageSegment, value: unknown, frames: BinaryWriter): void {
    const binary = BinaryPayloadCodec.#getBinaryType(type);

    switch (segment) {
      case MessageSegment.MessageItem:
        return binary.writeMessageItem?.(frames, value);
      case MessageSegment.MessageEnd:
        return binary.writeMessageEnd?.(frames, value);
      case MessageSegment.ResponseStart:
        return binary.writeResponseStart?.(frames, value);
      case MessageSegment.ResponseItem:
        return binary.writeResponseItem?.(frames, value);
      case MessageSegment.ResponseEnd:
        return binary.writeResponseEnd?.(frames, value);
      case MessageSegment.Failure:
        return binary.writeFailure?.(frames, value);
      case MessageSegment.Message:
        return undefined;
    }
  }

  decodeSegment(type: IMessage, segment: MessageSegment, body: BinaryReader): unknown {
    const binary = BinaryPayloadCodec.#getBinaryType(type);

    switch (segment) {
      case MessageSegment.MessageItem:
        return binary.readMessageItem?.(body);
      case MessageSegment.MessageEnd:
        return binary.readMessageEnd?.(body);
      case MessageSegment.ResponseStart:
        return binary.readResponseStart?.(body);
      case MessageSegment.ResponseItem:
        return binary.readResponseItem?.(body);
      case MessageSegment.ResponseEnd:
        return binary.readResponseEnd?.(body);
      case MessageSegment.Failure:
        return binary.readFailure?.(body);
      case MessageSegment.Message:
        return undefined;
    }
  }

  encodeHandshake(handshake: IHandshake, kind: HandshakeValue, value: unknown, frames: BinaryWriter): void {
    const binary: BinaryHandshake = handshake;
    const write = binary[BinaryPayloadCodec.#WRITERS[kind]];

    if (typeof write !== 'function') throw new TypeError(`no writer for handshake ${HandshakeValue[kind]}`);
    write.call(handshake, frames, value);
  }

  decodeHandshake(handshake: IHandshake, kind: HandshakeValue, body: BinaryReader): unknown {
    const binary: BinaryHandshake = handshake;
    const read = binary[BinaryPayloadCodec.#READERS[kind]];

    if (typeof read !== 'function') throw new TypeError(`no reader for handshake ${HandshakeValue[kind]}`);

    return read.call(handshake, body);
  }

  static #getBinaryType(type: IMessage): BinaryMessageType {
    return type as unknown as BinaryMessageType;
  }
}
