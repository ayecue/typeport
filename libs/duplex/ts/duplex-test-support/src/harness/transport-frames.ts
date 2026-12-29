import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import {
  type Control,
  type Frame,
  FrameEncoder,
  FrameReader,
  NO_CONNECTION
} from '@typeport/duplex-transport/endpoint';
import { FrameKind } from '@typeport/duplex-core/wire';
import { type ErrorCode, Role, type Violation, CORE } from '@typeport/duplex-core';

type SegmentKind = Exclude<
  Extract<Frame, { body: BinaryReader }>['kind'],
  FrameKind.Message | FrameKind.Failure | FrameKind.ResponseItems | FrameKind.MessageItems
>;

const DECLARED_FAILURE = 0;
const LAST_FRAME = 0x80;
const MAX_ALIAS = 8191;

export type TestFrame =
  | { kind: FrameKind.Message; typeId: number; id: number | undefined; body: string }
  | { kind: SegmentKind; id: number; body: string }
  | { kind: FrameKind.ResponseItems | FrameKind.MessageItems; id: number; count: number; body: string }
  | { kind: FrameKind.Failure; id: number; code: ErrorCode | undefined; body: string }
  | { kind: FrameKind.ResponseCredit | FrameKind.MessageCredit; id: number; count: number }
  | { kind: FrameKind.Cancel; id: number }
  | { kind: FrameKind.Fragment; ends: boolean; bytes: string }
  | Control;

export interface TestBatch {
  channel: number;
  from: Role;
  connection: number;
  frames: TestFrame[];
}

export function encodeHex(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

export function decodeHex(text: string): Uint8Array {
  return Uint8Array.from(text.match(/../g) ?? [], (byte) => Number.parseInt(byte, 16));
}

export function writeToHex(write: (writer: BinaryWriter) => void): string {
  const writer = new BinaryWriter();

  write(writer);

  return encodeHex(writer.getBytes());
}

export function encodeViolation(violation: Violation, minor = BinaryWriter.NEWEST_MINOR): string {
  return writeToHex((writer) => {
    writer.minor = minor;
    writer.writeU8(violation.requirement - 1);
    writer.writeLength(violation.path.length);
    for (const field of violation.path) writer.writeU32(field);
  });
}

type Route = { from: Role; channel: number; connection: number | undefined };
type TestSlice = { bytes: Uint8Array; finalFragment?: boolean } & (
  { route: Route; alias?: number } | { route?: undefined; alias: number }
);

/** Follow SPEC.md's batch layout independently of the transport under test, including malformed final slices. */
export function encodeSlices(slices: readonly TestSlice[], truncated?: Uint8Array): Uint8Array {
  const writer = new BinaryWriter();
  const count = slices.length + Number(truncated !== undefined);

  if (count === 0) throw new RangeError('a batch of no slices');
  writer.writeU8(CORE.major);
  writer.writeU32(count);
  for (const [index, { route, alias, bytes, finalFragment }] of slices.entries()) {
    if (route === undefined) writer.writeU32(alias * 2);
    else {
      writer.writeU32(alias === undefined ? 0 : alias * 2 - 1);
      writer.writeU32(route.from);
      writer.writeFixed32(route.channel);
      writer.writeFixed32(route.connection ?? NO_CONNECTION);
    }

    if (index + 1 < count) writer.writeLength(bytes.length + (finalFragment === undefined ? 0 : 2));
    if (finalFragment !== undefined) {
      writer.writeByte(FrameKind.Fragment | LAST_FRAME);
      writer.writeBool(finalFragment);
    }

    writer.writeRaw(bytes);
  }

  if (truncated !== undefined) writer.writeRaw(truncated);

  return writer.copyBytes();
}

export class TestAliasTable {
  readonly #aliases = new Map<number, Route>();

  read(postedBatch: unknown): TestBatch[] {
    return this.readKeyedSlices(postedBatch).map(({ batch }) => batch);
  }

  readKeyedSlices(postedBatch: unknown): { key: string; batch: TestBatch }[] {
    const bytes = postedBatch instanceof ArrayBuffer ? new Uint8Array(postedBatch) : postedBatch;

    if (!(bytes instanceof Uint8Array)) throw new TypeError(`no batch: ${String(postedBatch)}`);

    const batch = new BinaryReader(bytes);
    const slices: { key: string; batch: TestBatch }[] = [];

    batch.readU8();

    const count = batch.readU32();

    if (count === 0) throw new RangeError('a batch of no slices');
    for (let index = 0; index < count; index++) {
      const { key, route } = this.#readRoute(batch);
      const length = index + 1 === count ? batch.unreadLength : batch.readLength();
      const start = batch.offset;

      batch.skip(length);

      const frames: TestFrame[] = [];
      const reader = new FrameReader(bytes, start, batch.offset);

      for (let frame = reader.readNext(); frame !== undefined; frame = reader.readNext()) {
        if (frame.kind === FrameKind.Fragment) {
          frames.push({ kind: frame.kind, ends: frame.isLastPiece, bytes: encodeHex(frame.bytes) });
        } else if (frame.kind === FrameKind.Failure && frame.violation !== undefined) {
          const { violation, ...failure } = frame;
          const tail = encodeHex(frame.body.buffer.subarray(frame.body.offset, frame.body.end));

          frames.push({
            ...failure,
            body: encodeViolation(violation) + tail
          } as TestFrame);
        } else if ('body' in frame) {
          const tail = encodeHex(frame.body.buffer.subarray(frame.body.offset, frame.body.end));

          frames.push({ ...frame, body: tail } as TestFrame);
        } else {
          frames.push(frame);
        }

        reader.skipFrame();
      }

      const { channel, from, connection } = route;

      slices.push({ key, batch: { channel, from, connection: connection ?? NO_CONNECTION, frames } });
    }

    return slices;
  }

  #readRoute(reader: BinaryReader): { key: string; route: Route } {
    const key = reader.readU32();

    if (key !== 0 && key % 2 === 0) {
      const route = this.#aliases.get(key / 2);

      if (route === undefined) throw new TypeError(`an alias never announced: ${key / 2}`);

      return { key: 'Alias', route };
    }

    const from = reader.readU32();

    if (Role[from] === undefined) throw new RangeError(`invalid role: ${from}`);

    const route = { from, channel: reader.readFixed32(), connection: reader.readFixed32() };

    if (key === 0) return { key: 'NoAlias', route };

    const alias = (key + 1) / 2;

    if (alias <= MAX_ALIAS) this.#aliases.set(alias, route);

    return { key: 'Announcement', route };
  }
}

export function decode(postedBatch: unknown): TestBatch {
  const slices = new TestAliasTable().read(postedBatch);

  if (slices.length !== 1) throw new TypeError(`a batch of ${slices.length} slices`);

  return slices[0]!;
}

export interface UnknownFrame {
  readonly at: number;
  readonly kind: number;
  readonly payload: string;
}

export function encodeFrame(frame: TestFrame): Uint8Array {
  return encodeFrames([frame], []).writer.copyBytes();
}

export function encode(batch: TestBatch, unknown: readonly UnknownFrame[] = []): Uint8Array {
  const { writer, last } = encodeFrames(batch.frames, unknown);

  if (last === undefined) throw new TypeError('a batch of no frames');

  const bytes = writer.getBytes();
  const start = BinaryReader.findVaruintEnd(bytes, last + 1);

  if (start === undefined) throw new RangeError('a truncated frame');
  // Only the last frame omits its length in a complete slice.
  bytes[last] = bytes[last]! | LAST_FRAME;
  bytes.copyWithin(last + 1, start);

  return encodeSlices([{ route: batch, bytes: bytes.subarray(0, last + 1 + bytes.length - start) }]);
}

function encodeFrames(
  testFrames: readonly TestFrame[],
  unknown: readonly UnknownFrame[]
): { writer: BinaryWriter; last: number | undefined } {
  const writer = new BinaryWriter();
  const frames = new FrameEncoder(writer);
  const writeSegment = (kind: FrameKind, id: number, body: string, failure = false) => {
    const payload = new BinaryWriter();

    payload.writeU32(id);
    if (failure) payload.writeU32(DECLARED_FAILURE);
    payload.writeRaw(decodeHex(body));
    frames.writeRawFrame(kind, payload.getBytes());
  };

  const writeUnknown = (at: number) => {
    for (const frame of unknown.filter((frame) => frame.at === at))
      frames.writeRawFrame(frame.kind, decodeHex(frame.payload));
  };

  for (const [index, frame] of testFrames.entries()) {
    writeUnknown(index);
    switch (frame.kind) {
      case FrameKind.Message:
        frames.writeEncodedMessage(frame.typeId, frame.id, decodeHex(frame.body));
        break;
      case FrameKind.ResponseEnd:
      case FrameKind.ResponseStart:
      case FrameKind.ResponseItem:
      case FrameKind.MessageItem:
      case FrameKind.MessageEnd:
        writeSegment(frame.kind, frame.id, frame.body);
        break;
      case FrameKind.ResponseItems:
      case FrameKind.MessageItems: {
        const payload = new BinaryWriter();

        payload.writeU32(frame.id);
        payload.writeByte(frame.count & 0xff);
        payload.writeByte((frame.count >>> 8) & 0xff);
        payload.writeRaw(decodeHex(frame.body));
        frames.writeRawFrame(frame.kind, payload.getBytes());
        break;
      }

      case FrameKind.Failure:
        if (frame.code === undefined) writeSegment(FrameKind.Failure, frame.id, frame.body, true);
        else if (frame.body === '') frames.writeRejection(frame.id, frame.code);
        else {
          const payload = new BinaryWriter();

          payload.writeU32(frame.id);
          payload.writeU32(frame.code);
          payload.writeRaw(decodeHex(frame.body));
          frames.writeRawFrame(FrameKind.Failure, payload.getBytes());
        }

        break;
      case FrameKind.ResponseCredit:
      case FrameKind.MessageCredit:
        frames.writeCredit(frame.kind, frame.id, frame.count);
        break;
      case FrameKind.Cancel:
        frames.cancel(frame.id);
        break;
      case FrameKind.Fragment: {
        const bytes = decodeHex(frame.bytes);
        const payload = new Uint8Array(bytes.length + 1);

        payload[0] = frame.ends ? 1 : 0;
        payload.set(bytes, 1);
        frames.writeRawFrame(FrameKind.Fragment, payload);
        break;
      }

      default:
        frames.writeControl(frame);
    }
  }

  writeUnknown(testFrames.length);

  return { writer, last: frames.lastFrameStart };
}
