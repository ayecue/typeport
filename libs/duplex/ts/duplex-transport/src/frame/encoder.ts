import type { BinaryWriter } from '@typeport/typecast-binary';
import { AckCodec, CloseCodec, OpenCodec, RefuseCodec, ViolationCodec } from '../codec/definition.generated.js';
import { ChannelError } from '../errors/channel.js';
import { Ack, Close, FrameKind, Open, Refuse, Version } from '@typeport/duplex-core/wire';
import {
  ErrorCode,
  Requirement,
  Violation,
  type VersionNumber,
  MessageSegment,
  type AnyMessage,
  type IMessage
} from '@typeport/duplex-core';

import type { Control } from './control.js';
import { MessageKey } from './key.js';
import { MAX_PACKED_FRAME_BYTES, StreamPack, type StreamItemKind } from './packed.js';

export const DECLARED_FAILURE = 0;
export const NO_LIMIT = Number.POSITIVE_INFINITY;
export { MAX_PACKED_FRAME_BYTES };

const LENGTH_PLACEHOLDER = 0;

export interface PayloadEncoder {
  encodeMessage(message: AnyMessage, frames: BinaryWriter): void;
  encodeSegment(type: IMessage, segment: MessageSegment, value: unknown, frames: BinaryWriter): void;
}

export class FrameEncoder {
  lastFrameStart: number | undefined;
  readonly #writer: BinaryWriter;
  #limit = NO_LIMIT;

  constructor(writer: BinaryWriter) {
    this.#writer = writer;
  }

  get minor(): number {
    return this.#writer.minor;
  }

  set minor(minor: number) {
    this.#writer.minor = minor;
  }

  validate(validates: boolean, limit: number): void {
    this.#writer.validate(validates);
    this.#limit = limit;
  }

  appendFrame(bytes: Uint8Array): void {
    const start = this.#writer.size;

    this.#writer.writeRaw(bytes);
    this.lastFrameStart = start;
  }

  appendWrittenFrame(source: BinaryWriter, size: number): void {
    const start = this.#writer.size;

    this.#writer.writeFrom(source, size);
    this.lastFrameStart = start;
  }

  writeRawFrame(kind: number, payload: Uint8Array): void {
    const writer = this.#writer;
    const start = writer.size;

    writer.writeByte(kind);
    writer.writeLength(payload.length);
    writer.writeRaw(payload);
    this.lastFrameStart = start;
  }

  writeMessage(typeId: number, id: number | undefined, codec: PayloadEncoder, message: AnyMessage): void {
    const writer = this.#writer;
    const start = this.#startFrame(FrameKind.Message);

    try {
      writer.writeU32(MessageKey.create(typeId, id !== undefined));
      if (id !== undefined) writer.writeU32(id);

      const bodyStart = writer.size;

      codec.encodeMessage(message, writer);
      FrameEncoder.#enforceLimit(writer, bodyStart, this.#limit);
    } catch (error) {
      writer.truncate(start);
      throw error;
    }

    this.#finishFrame(start);
  }

  writeEncodedMessage(typeId: number, id: number | undefined, body: Uint8Array): void {
    const writer = this.#writer;
    const start = this.#startFrame(FrameKind.Message);

    writer.writeU32(MessageKey.create(typeId, id !== undefined));
    if (id !== undefined) writer.writeU32(id);
    writer.writeRaw(body);
    this.#finishFrame(start);
  }

  writeSegment(segment: MessageSegment, id: number, codec: PayloadEncoder, type: IMessage, value: unknown): void {
    this.lastFrameStart = FrameEncoder.writeSegmentTo(this.#writer, this.#limit, segment, id, codec, type, value);
  }

  /** Encode into a one-use writer without allocating a frame encoder for each item. */
  static writeSegmentTo(
    writer: BinaryWriter,
    limit: number,
    segment: MessageSegment,
    id: number,
    codec: PayloadEncoder,
    type: IMessage,
    value: unknown
  ): number {
    const start = writer.size;

    writer.writeByte(FrameEncoder.#mapKind(segment));
    writer.writeByte(LENGTH_PLACEHOLDER);

    try {
      writer.writeU32(id);
      if (segment === MessageSegment.Failure) writer.writeU32(DECLARED_FAILURE);

      const body = writer.size;

      codec.encodeSegment(type, segment, value, writer);
      FrameEncoder.#enforceLimit(writer, body, limit);
    } catch (error) {
      writer.truncate(start);
      throw error;
    }

    writer.finishLength(start + 1);

    return start;
  }

  static writePackedItemsTo(
    writer: BinaryWriter,
    limit: number,
    maxFrame: number,
    itemKind: StreamItemKind,
    id: number,
    maxCount: number,
    writeNext: (writer: BinaryWriter) => boolean,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } {
    return StreamPack.writeBulk(writer, limit, maxFrame, itemKind, id, maxCount, writeNext, acceptItem);
  }

  static enforceLimit(writer: BinaryWriter, bodyStart: number, limit: number): void {
    FrameEncoder.#enforceLimit(writer, bodyStart, limit);
  }

  writeCredit(kind: FrameKind.ResponseCredit | FrameKind.MessageCredit, id: number, count: number): void {
    const start = this.#startFrame(kind);

    this.#writer.writeU32(id);
    this.#writer.writeU32(count);
    this.#finishFrame(start);
  }

  writeRejection(id: number, code: ErrorCode, violation?: Violation): void {
    const start = this.#startFrame(FrameKind.Failure);

    this.#writer.writeU32(id);
    if (code === ErrorCode.Invalid) this.#writeInvalid(violation);
    else this.#writer.writeU32(ErrorCode[code] === undefined ? ErrorCode.HandlerFailure : code);
    this.#finishFrame(start);
  }

  #writeInvalid(violation: Violation | undefined): void {
    const writer = this.#writer;
    const offset = writer.size;

    try {
      if (violation !== undefined && Requirement[violation.requirement] !== undefined) {
        writer.writeU32(ErrorCode.Invalid);
        ViolationCodec.write(writer, violation);

        return;
      }
    } catch {
      // Handler code can throw partway through a violation. Invalid requires the entire body.
      writer.truncate(offset);
    }

    writer.writeU32(ErrorCode.HandlerFailure);
  }

  cancel(id: number): void {
    const start = this.#startFrame(FrameKind.Cancel);

    this.#writer.writeU32(id);
    this.#finishFrame(start);
  }

  writeControl(control: Control): void {
    const writer = this.#writer;
    const start = this.#startFrame(control.kind);

    try {
      FrameEncoder.#writeControl(writer, control);
    } catch (error) {
      writer.truncate(start);
      throw error;
    }

    this.#finishFrame(start);
  }

  static #enforceLimit(writer: BinaryWriter, bodyStart: number, limit: number): void {
    if (writer.size - bodyStart > limit)
      throw ChannelError.createInvalid(new Violation({ path: [], requirement: Requirement.Limit }));
  }

  #startFrame(kind: FrameKind): number {
    const writer = this.#writer;
    const start = writer.size;

    writer.writeByte(kind);
    writer.writeByte(LENGTH_PLACEHOLDER);

    return start;
  }

  #finishFrame(start: number): void {
    this.#writer.finishLength(start + 1);
    this.lastFrameStart = start;
  }

  static #writeControl(writer: BinaryWriter, control: Control): void {
    switch (control.kind) {
      case FrameKind.Open:
        OpenCodec.write(
          writer,
          new Open({
            id: control.id,
            core: FrameEncoder.#toVersion(control.core),
            protocol: FrameEncoder.#toVersion(control.protocol),
            fingerprint: control.fingerprint
          })
        );
        writer.writeRaw(control.payload);
        break;
      case FrameKind.Ack:
        AckCodec.write(
          writer,
          new Ack({
            id: control.id,
            connection: control.connection,
            core: FrameEncoder.#toVersion(control.core),
            protocol: FrameEncoder.#toVersion(control.protocol),
            fingerprint: control.fingerprint,
            deprecation: control.deprecation
          })
        );
        writer.writeRaw(control.payload);
        break;
      case FrameKind.Refuse:
        RefuseCodec.write(
          writer,
          new Refuse({
            id: control.id,
            reason: control.reason,
            core: FrameEncoder.#toVersion(control.core),
            protocol: FrameEncoder.#toVersion(control.protocol),
            majors: control.majors
          })
        );
        writer.writeRaw(control.payload);
        break;
      case FrameKind.Close:
        CloseCodec.write(writer, new Close({ reason: control.reason }));
        break;
      default:
        break;
    }
  }

  static #mapKind(segment: MessageSegment): FrameKind {
    switch (segment) {
      case MessageSegment.Message:
        throw new TypeError('a message is written by `message`');
      case MessageSegment.MessageItem:
        return FrameKind.MessageItem;
      case MessageSegment.MessageEnd:
        return FrameKind.MessageEnd;
      case MessageSegment.ResponseEnd:
        return FrameKind.ResponseEnd;
      case MessageSegment.ResponseStart:
        return FrameKind.ResponseStart;
      case MessageSegment.ResponseItem:
        return FrameKind.ResponseItem;
      case MessageSegment.Failure:
        return FrameKind.Failure;
    }
  }

  static #toVersion(version: VersionNumber): Version {
    return new Version({ major: version.major, minor: version.minor });
  }
}
