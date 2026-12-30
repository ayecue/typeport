import { BinaryReader, BinaryWriter, CONTINUATION } from '@typeport/typecast-binary';
import {
  AckCodec,
  CloseCodec,
  OpenCodec,
  RefuseCodec,
  VersionCodec,
  ViolationCodec
} from '../codec/definition.generated.js';
import { CORE, ErrorCode, type Violation, type VersionNumber } from '@typeport/duplex-core';
import { FrameKind, type Version } from '@typeport/duplex-core/wire';

import type { Control } from './control.js';
import { DECLARED_FAILURE } from './encoder.js';
import { FRAME_KIND_MASK, LAST_FRAME, MessageKey } from './key.js';

const CORE_1 = 1;

export const ERR_FRAME_TRUNCATION = 'a truncated frame';

/** A one-byte length lets the permit check the frame without creating a view of its scratch buffer. */
export function getShortFrameEnd(source: BinaryWriter): number | undefined {
  const length = BinaryWriter.getByte(source, 1);

  return length !== undefined && length < CONTINUATION ? 2 + length : undefined;
}

export type SegmentKind =
  | FrameKind.ResponseEnd
  | FrameKind.ResponseStart
  | FrameKind.ResponseItem
  | FrameKind.MessageItem
  | FrameKind.MessageEnd;

export type Frame =
  | { kind: FrameKind.Message; typeId: number; id: number | undefined; body: BinaryReader }
  | { kind: SegmentKind; id: number; body: BinaryReader }
  | { kind: FrameKind.ResponseItems | FrameKind.MessageItems; id: number; count: number; body: BinaryReader }
  | { kind: FrameKind.Failure; id: number; code: ErrorCode | undefined; violation?: Violation; body: BinaryReader }
  | { kind: FrameKind.ResponseCredit | FrameKind.MessageCredit; id: number; count: number }
  | { kind: FrameKind.Cancel; id: number }
  | { kind: FrameKind.Fragment; isLastPiece: boolean; bytes: Uint8Array }
  | Control;

export interface FrameHead {
  readonly kind: FrameKind;
  readonly length: number;
  readonly id: number | undefined;
}

export interface RawFrame {
  readonly kind: number;
  readonly start: number;
  readonly end: number;
}

export class FrameReader {
  readonly #reader: BinaryReader;
  readonly #end: number;
  coreMinor = BinaryReader.NEWEST_MINOR;
  protocolMinor = BinaryReader.NEWEST_MINOR;
  /** From the batch header. Selects the layout of `Open` and is part of the `Listen` control. */
  batchCore = CORE.major;
  lastFrameLength = 0;

  constructor(batch: Uint8Array, start: number, end: number) {
    this.#reader = new BinaryReader(batch, start, end);
    this.#end = end;
  }

  static isStable(frame: Frame): boolean {
    return frame.kind === FrameKind.Listen || frame.kind === FrameKind.Open || frame.kind === FrameKind.Refuse;
  }

  readNextRaw(): RawFrame | undefined {
    const reader = this.#reader;

    reader.end = this.#end;
    if (reader.unreadLength === 0) return undefined;

    const kind = reader.readByte();
    const length = (kind & LAST_FRAME) === 0 ? reader.readLength() : reader.unreadLength;
    const start = reader.offset;
    const end = start + length;

    if (end > this.#end) throw new RangeError(ERR_FRAME_TRUNCATION);
    reader.offset = end;

    return { kind: kind & FRAME_KIND_MASK, start, end };
  }

  tryReadAckConnection(frame: RawFrame): number | undefined {
    if (frame.kind !== FrameKind.Ack) return undefined;
    try {
      return AckCodec.read(new BinaryReader(this.#reader.buffer, frame.start, frame.end)).connection;
    } catch {
      // The relay defers rejecting malformed acknowledgments to the peer.
      return undefined;
    }
  }

  readNext(): Frame | undefined {
    const reader = this.#reader;
    const sliceEnd = this.#end;

    for (;;) {
      reader.end = sliceEnd;
      if (reader.unreadLength === 0) return undefined;

      const start = reader.offset;
      const byte = reader.readByte();
      const end = ((byte & LAST_FRAME) === 0 ? reader.readLength() : reader.unreadLength) + reader.offset;

      if (end > sliceEnd) throw new RangeError(ERR_FRAME_TRUNCATION);
      this.lastFrameLength = end - start;

      const kind = byte & FRAME_KIND_MASK;

      reader.end = end;
      reader.minor = FrameReader.isControl(kind) ? this.coreMinor : this.protocolMinor;

      const frame = FrameReader.#readFrame(kind, reader, this.batchCore);

      if (frame !== undefined) return frame;
      reader.offset = end;
    }
  }

  skipFrame(): void {
    this.#reader.offset = this.#reader.end;
  }

  static #readFrame(kind: number, reader: BinaryReader, batchCore: number): Frame | undefined {
    switch (kind) {
      case FrameKind.Message: {
        const key = reader.readU32();

        return {
          kind,
          typeId: MessageKey.getTypeId(key),
          id: MessageKey.hasId(key) ? reader.readU32() : undefined,
          body: reader
        };
      }

      case FrameKind.ResponseEnd:
      case FrameKind.ResponseStart:
      case FrameKind.ResponseItem:
      case FrameKind.MessageItem:
      case FrameKind.MessageEnd:
        return { kind, id: reader.readU32(), body: reader };
      case FrameKind.ResponseItems:
      case FrameKind.MessageItems: {
        const id = reader.readU32();
        const low = reader.readByte();
        const high = reader.readByte();
        const count = low | (high << 8);

        if (count === 0) throw new RangeError('a packed item frame of no items');

        const bodyStart = reader.offset;

        for (let index = 0; index < count; index++) {
          const itemLength = reader.readLength();

          if (itemLength > reader.end - reader.offset) throw new RangeError(ERR_FRAME_TRUNCATION);
          reader.offset += itemLength;
        }

        if (reader.offset !== reader.end) throw new RangeError('trailing bytes in a packed item frame');

        const items = new BinaryReader(reader.buffer, bodyStart, reader.end);

        items.minor = reader.minor;

        return { kind, id, count, body: items };
      }

      case FrameKind.Failure: {
        const id = reader.readU32();
        const code = reader.readU32();

        if (code === DECLARED_FAILURE) return { kind, id, code: undefined, body: reader };
        if (ErrorCode[code] === undefined) throw new RangeError(`no error code ${code}`);
        if (code === ErrorCode.Invalid) return { kind, id, code, violation: ViolationCodec.read(reader), body: reader };

        return { kind, id, code, body: reader };
      }

      case FrameKind.ResponseCredit:
      case FrameKind.MessageCredit: {
        const id = reader.readU32();

        return { kind, id, count: reader.readU32() };
      }

      case FrameKind.Cancel:
        return { kind, id: reader.readU32() };
      case FrameKind.Fragment: {
        const isLastPiece = reader.readBool();

        return { kind, isLastPiece, bytes: reader.buffer.subarray(reader.offset, reader.end) };
      }

      case FrameKind.Listen:
        return batchCore === CORE.major ? { kind } : { kind, coreMajor: batchCore };
      case FrameKind.Ping:
      case FrameKind.Pong:
        return { kind };
      case FrameKind.Open: {
        const { id, core, protocol, fingerprint } =
          batchCore === CORE_1 ? FrameReader.#readCore1Open(reader) : OpenCodec.read(reader);

        return {
          kind,
          id,
          core: FrameReader.#toVersionNumber(core),
          protocol: FrameReader.#toVersionNumber(protocol),
          fingerprint,
          payload: FrameReader.#getRemainder(reader)
        };
      }

      case FrameKind.Ack: {
        const { id, connection, core, protocol, fingerprint, deprecation } = AckCodec.read(reader);

        return {
          kind,
          id,
          connection,
          core: FrameReader.#toVersionNumber(core),
          protocol: FrameReader.#toVersionNumber(protocol),
          fingerprint,
          deprecation,
          payload: FrameReader.#getRemainder(reader)
        };
      }

      case FrameKind.Refuse: {
        const { id, reason: code, core, protocol, majors } = RefuseCodec.read(reader);
        const reason: ErrorCode = ErrorCode[code] === undefined ? ErrorCode.VersionMismatch : code;

        return {
          kind,
          id,
          reason,
          core: FrameReader.#toVersionNumber(core),
          protocol: FrameReader.#toVersionNumber(protocol),
          majors,
          payload: FrameReader.#getRemainder(reader)
        };
      }

      case FrameKind.Close:
        return { kind, reason: CloseCodec.read(reader).reason };
      default:
        return undefined;
    }
  }

  /** Core 1 encodes the fingerprint after the versions. */
  static #readCore1Open(reader: BinaryReader): { id: number; core: Version; protocol: Version; fingerprint: number } {
    const id = reader.readFixed32();
    const core = VersionCodec.read(reader);
    const protocol = VersionCodec.read(reader);

    return { id, core, protocol, fingerprint: reader.readFixed32() };
  }

  static isControl(kind: number): boolean {
    return kind >= FrameKind.Listen && kind <= FrameKind.Close;
  }

  static getFragmentContent(bytes: Uint8Array, start: number): number {
    if ((bytes[start]! & FRAME_KIND_MASK) !== FrameKind.Fragment) return start;

    const flag = BinaryReader.findVaruintEnd(bytes, start + 1);

    if (flag === undefined || flag >= bytes.length) throw new RangeError(ERR_FRAME_TRUNCATION);

    return flag + 1;
  }

  static getEnd(bytes: Uint8Array, offset: number): number | undefined {
    const start = offset + 1;
    const first = bytes[start];

    if (first === undefined) return undefined;
    if ((first & CONTINUATION) === 0) return start + 1 + first;
    if (first < 0xc0) {
      if (start + 2 > bytes.length) return undefined;

      const length = (first & 0x3f) | (bytes[start + 1]! << 6);

      return length < 128 ? undefined : start + 2 + length;
    }

    const tail = Math.clz32(~first & 0xff) - 24;

    if (tail > 4) return undefined;

    const payload = start + 1 + tail;

    if (payload > bytes.length) return undefined;

    let length: number;
    let minCanonical: number;

    if (tail === 2) {
      length = (first & 0x1f) | ((bytes[start + 1]! | (bytes[start + 2]! << 8)) << 5);
      minCanonical = 16_384;
    } else if (tail === 3) {
      length = (first & 0x0f) | ((bytes[start + 1]! | (bytes[start + 2]! << 8) | (bytes[start + 3]! << 16)) << 4);
      minCanonical = 2_097_152;
    } else {
      length =
        (first & 0x07) +
        (bytes[start + 1]! + bytes[start + 2]! * 0x100 + bytes[start + 3]! * 0x10000 + bytes[start + 4]! * 0x1000000) *
          8;
      minCanonical = 268_435_456;
    }

    if (length < minCanonical || length > 0xffff_ffff) return undefined;

    return payload + length;
  }

  static readHead(bytes: Uint8Array): FrameHead | undefined {
    const reader = new BinaryReader(bytes);
    let kind: number;
    let length: number;

    try {
      const byte = reader.readByte();

      kind = byte & FRAME_KIND_MASK;
      length = ((byte & LAST_FRAME) === 0 ? reader.readLength() : reader.unreadLength) + reader.offset;
    } catch {
      return undefined;
    }

    if (FrameKind[kind] === undefined) return undefined;

    return { kind, length, id: FrameReader.#readId(kind, reader) };
  }

  static #readId(kind: number, reader: BinaryReader): number | undefined {
    try {
      if (kind !== FrameKind.Message)
        return FrameReader.isControl(kind) || kind === FrameKind.Fragment ? undefined : reader.readU32();

      const key = reader.readU32();

      return MessageKey.hasId(key) ? reader.readU32() : undefined;
    } catch {
      return undefined;
    }
  }

  static #toVersionNumber(version: Version): VersionNumber {
    return { major: version.major, minor: version.minor };
  }

  static #getRemainder(reader: BinaryReader): Uint8Array {
    const remainder = reader.buffer.slice(reader.offset, reader.end);

    reader.offset = reader.end;

    return remainder;
  }
}
