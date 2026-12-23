import type { BinaryWriter } from '@typeport/typecast-binary';
import { ChannelError } from '../errors.js';
import { DECLARED_FAILURE, ID_FLAG, LENGTH_PLACEHOLDER } from '../const.js';
import {
  Ack,
  Close,
  FrameKind,
  Open,
  Refuse,
  Version,
  type ErrorCode,
  Requirement,
  Violation
} from '../definition.generated.js';
import type { VersionNumber } from '../protocol/index.js';
import { MessageSegment, type AnyMessage, type IMessage } from '../protocol/message.js';
import type { PayloadCodec } from '../protocol/payload-codec.js';
import type { Control } from './control.js';

export const MessageKey = {
  create(typeId: number, hasId: boolean): number {
    return typeId * 2 + (hasId ? ID_FLAG : 0);
  },

  getTypeId(key: number): number {
    return Math.floor(key / 2);
  },

  hasId(key: number): boolean {
    return key % 2 === ID_FLAG;
  }
};

export class FrameEncoder {
  lastFrameStart: number | undefined;
  readonly #writer: BinaryWriter;
  #limit = Number.POSITIVE_INFINITY;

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

  writeRawFrame(kind: number, payload: Uint8Array): void {
    const writer = this.#writer;
    const start = writer.size;

    writer.writeByte(kind);
    writer.writeLength(payload.length);
    writer.writeRaw(payload);
    this.lastFrameStart = start;
  }

  writeMessage(typeId: number, id: number | undefined, codec: PayloadCodec, message: AnyMessage): void {
    const writer = this.#writer;
    const start = this.#startFrame(FrameKind.Message);

    try {
      writer.writeU32(MessageKey.create(typeId, id !== undefined));
      if (id !== undefined) writer.writeU32(id);

      const bodyStart = writer.size;

      codec.encodeMessage(message, writer);
      this.#enforceLimit(bodyStart);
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

  writeSegment(segment: MessageSegment, id: number, codec: PayloadCodec, type: IMessage, value: unknown): void {
    const writer = this.#writer;
    const start = this.#startFrame(FrameEncoder.#mapKind(segment));

    try {
      writer.writeU32(id);
      if (segment === MessageSegment.Failure) writer.writeU32(DECLARED_FAILURE);

      const body = writer.size;

      codec.encodeSegment(type, segment, value, writer);
      this.#enforceLimit(body);
    } catch (error) {
      writer.truncate(start);
      throw error;
    }

    this.#finishFrame(start);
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
    this.#writer.writeU32(code);
    violation?.write(this.#writer);
    this.#finishFrame(start);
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

  #enforceLimit(bodyStart: number): void {
    if (this.#writer.size - bodyStart > this.#limit)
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
        new Open({
          id: control.id,
          core: FrameEncoder.#toVersion(control.core),
          protocol: FrameEncoder.#toVersion(control.protocol),
          fingerprint: control.fingerprint
        }).write(writer);
        writer.writeRaw(control.payload);
        break;
      case FrameKind.Ack:
        new Ack({
          id: control.id,
          connection: control.connection,
          core: FrameEncoder.#toVersion(control.core),
          protocol: FrameEncoder.#toVersion(control.protocol),
          fingerprint: control.fingerprint,
          deprecation: control.deprecation
        }).write(writer);
        writer.writeRaw(control.payload);
        break;
      case FrameKind.Refuse:
        new Refuse({
          id: control.id,
          reason: control.reason,
          core: FrameEncoder.#toVersion(control.core),
          protocol: FrameEncoder.#toVersion(control.protocol),
          majors: control.majors
        }).write(writer);
        writer.writeRaw(control.payload);
        break;
      case FrameKind.Close:
        new Close({ reason: control.reason }).write(writer);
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
