import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import type { IHandshake } from './index.js';
import { MessageSegment, type AnyMessage, type IMessage } from './message.js';

export enum HandshakeValue {
  Open = 0,
  Ack = 1,
  Refusal = 2
}

/** Frames use duplex's binary layout with any codec. */
export interface PayloadCodec {
  encodeMessage(message: AnyMessage, frames: BinaryWriter): void;
  decodeMessage(type: IMessage, body: BinaryReader): AnyMessage;
  encodeSegment(type: IMessage, segment: MessageSegment, value: unknown, frames: BinaryWriter): void;
  decodeSegment(type: IMessage, segment: MessageSegment, body: BinaryReader): unknown;
  encodeHandshake(handshake: IHandshake, kind: HandshakeValue, value: unknown, frames: BinaryWriter): void;
  decodeHandshake(handshake: IHandshake, kind: HandshakeValue, body: BinaryReader): unknown;
}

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
    switch (kind) {
      case HandshakeValue.Open:
        return handshake.writeOpen(frames, value as never);
      case HandshakeValue.Ack:
        return handshake.writeAck(frames, value as never);
      case HandshakeValue.Refusal:
        return handshake.writeRefusal(frames, value as never);
    }
  }

  decodeHandshake(handshake: IHandshake, kind: HandshakeValue, body: BinaryReader): unknown {
    switch (kind) {
      case HandshakeValue.Open:
        return handshake.readOpen(body);
      case HandshakeValue.Ack:
        return handshake.readAck(body);
      case HandshakeValue.Refusal:
        return handshake.readRefusal(body);
    }
  }

  static #getBinaryType(type: IMessage): BinaryMessageType {
    return type as unknown as BinaryMessageType;
  }
}
