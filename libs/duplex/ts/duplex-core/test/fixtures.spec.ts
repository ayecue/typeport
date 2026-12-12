import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { Ajv2020 } from 'ajv/dist/2020.js';
import { afterEach, beforeEach, describe, expect, inject, it, vi } from 'vitest';

import { FrameKind } from '../src/definition.generated.js';
import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';

import { ChannelError, ErrorCode, Role } from '../src/index.js';
import * as client from './calculator.client.generated.js';
import { DivisionFailure, Phase } from './calculator.provider.generated.js';
import * as provider from './calculator.provider.generated.js';
import { DefaultLayout, Example, GREETING, PRECISION, Shape, Signal } from './layouts.generated.js';
import * as member from './login.client.generated.js';
import {
  addFrame,
  createConnectedClient,
  createConnectedProvider,
  CONNECTION,
  Logger,
  MemoryDriver,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from './support/channel.js';
import {
  ALIASED_BATCH,
  BATCH,
  bodies,
  Decliner,
  DEFAULTS_OF_MINOR_0,
  FAILURE_BATCH,
  fixtures,
  layouts,
  MALFORMED_TEXT_BODY,
  OPEN_BATCH,
  read,
  SECURE_FIXTURES
} from './support/fixtures.js';
import { decode, encodeHex, decodeHex, writeToHex } from './support/frames.js';

describe('defaults', () => {
  it('should fill the defaults of a struct', () => {
    const defaults = new DefaultLayout({ offset: 5 });

    expect([defaults.precision, defaults.greeting, defaults.signal, defaults.ratio, defaults.offset]).toEqual([
      PRECISION,
      GREETING,
      Signal.Kill,
      0.5,
      5
    ]);
    expect([defaults.note, defaults.initial, defaults.loud, defaults.level]).toEqual([null, 'a', true, 7]);
  });

  it('should read a field a peer of an older minor left out as its default', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    new DefaultLayout({ level: 1, precision: 4 }).write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    const read = DefaultLayout.read(reader);

    expect([read.level, read.precision]).toEqual([7, 4]);
  });

  it('should write for minor 0 as the crate does', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    new DefaultLayout({}).write(writer);
    expect(encodeHex(writer.getBytes())).toBe(fixtures[DEFAULTS_OF_MINOR_0]);
  });
});

describe('binary layouts', () => {
  it.each(layouts)('should lay out %s as the crate does', (name, value, layout) => {
    const bytes = writeToHex((writer) => value.write(writer));

    expect(bytes).toBe(fixtures[name]);
    expect(read(layout, bytes)).toEqual(value);
  });

  it('should lay out message bodies as the crate does', () => {
    const encodedBodies = Object.entries(bodies).map(([name, body]) => [name, body()]);

    for (const [name, body] of encodedBodies) expect(body, name).toBe(fixtures[name!]);
  });

  it('should describe its fixtures as their schema says', () => {
    const schema = JSON.parse(readFileSync(join(inject('duplex'), 'schema/binary.schema.json'), 'utf8'));
    const validate = new Ajv2020().compile(schema);
    const valid = validate(fixtures);

    expect(validate.errors ?? []).toEqual([]);
    expect(valid).toBe(true);
  });

  it('should refuse to write a text with an unpaired surrogate', () => {
    const writer = new BinaryWriter();
    const writeText = () => writer.writeString('a\ud800b');

    expect(writeText).toThrow(TypeError);
  });

  it('should refuse a text that is not UTF-8', () => {
    const reader = new BinaryReader(decodeHex(fixtures[MALFORMED_TEXT_BODY]!));
    const readLog = () => client.Log.read(reader);

    expect(readLog).toThrow();
  });

  it('should cover every binary fixture', () => {
    const coveredFixtures = [
      ...layouts.map(([name]) => name),
      DEFAULTS_OF_MINOR_0,
      ...Object.keys(bodies),
      BATCH,
      ALIASED_BATCH,
      FAILURE_BATCH,
      OPEN_BATCH,
      MALFORMED_TEXT_BODY,
      ...SECURE_FIXTURES
    ].sort();

    expect(coveredFixtures).toEqual(Object.keys(fixtures).sort());
  });

  it('should read every optional state back', () => {
    const notes = ['progressBody', 'progressAbsentBody', 'progressNullBody'].map(
      (name) => read(provider.Progress, fixtures[name]!).note
    );

    expect(notes).toEqual(['almost', undefined, null]);
  });

  it('should refuse to read a record key named __proto__', () => {
    const counts: Record<string, number> = {};

    Object.defineProperty(counts, '__proto__', { value: 7, enumerable: true, writable: true, configurable: true });

    const progressMessage = new provider.Progress({
      phase: Phase.Active,
      doneShare: null,
      steps: [],
      counts,
      note: undefined,
      eta: undefined
    });
    const writer = new BinaryWriter();

    progressMessage.write(writer);

    const readProgress = () => provider.Progress.read(new BinaryReader(writer.getBytes()));

    expect(readProgress).toThrow('a record key is `__proto__`');
  });

  it('should reject flags no field uses', () => {
    const readExample = () => read(Example, '020000');

    expect(readExample).toThrow('invalid flags');
  });

  it('should reject an index that tags no variant or member', () => {
    const readVariant = () => read(Shape, '03');
    const readMember = () => read({ read: (reader) => Phase.read(reader) }, '03');

    expect(readVariant).toThrow('no variant 3 of `Shape`');
    expect(readMember).toThrow('no member 3 of `Phase`');
  });

  it('should write members as their given values, and reject a value no member has', () => {
    const bytes = writeToHex((writer) => Signal.write(writer, Signal.Kill));
    const readUnknownMember = () => read({ read: (reader) => Signal.read(reader) }, '03');

    expect(bytes).toBe('09');
    expect(readUnknownMember).toThrow('no member 3 of `Signal`');
  });

  it('should write and read every 64-bit integer, as Rust does', () => {
    const extremes: [string, (writer: BinaryWriter) => void, (reader: BinaryReader) => bigint, bigint][] = [
      [
        'ffffffffffffffffff01',
        (writer) => writer.writeU64(2n ** 64n - 1n),
        (reader) => reader.readU64(),
        2n ** 64n - 1n
      ],
      ['ffffffffffffffffff01', (writer) => writer.writeI64(-(2n ** 63n)), (reader) => reader.readI64(), -(2n ** 63n)],
      [
        'feffffffffffffffff01',
        (writer) => writer.writeI64(2n ** 63n - 1n),
        (reader) => reader.readI64(),
        2n ** 63n - 1n
      ],
      [
        'ffffffffffffffff',
        (writer) => writer.writeFixed64(2n ** 64n - 1n),
        (reader) => reader.readFixed64(),
        2n ** 64n - 1n
      ]
    ];

    for (const [bytes, write, readValue, value] of extremes) {
      expect(writeToHex(write)).toBe(bytes);
      expect(read({ read: readValue }, bytes)).toBe(value);
    }
  });

  it('should write and read 64-bit integers either side of where they stop fitting a number', () => {
    const zigzag = (value: bigint) => (value < 0n ? -value * 2n - 1n : value * 2n);
    const encodeVaruint = (value: bigint) => {
      let hex = '';

      for (; value >= 0x80n; value >>= 7n) hex += ((value & 0x7fn) | 0x80n).toString(16).padStart(2, '0');

      return hex + value.toString(16).padStart(2, '0');
    };

    const values = [2n ** 47n, 2n ** 48n, 2n ** 52n, 2n ** 53n, 2n ** 56n]
      .flatMap((edge) => [edge - 1n, edge, edge + 1n])
      .flatMap((value) => [value, -value]);

    for (const value of values) {
      const bytes = encodeVaruint(zigzag(value));

      expect(writeToHex((writer) => writer.writeI64(value))).toBe(bytes);
      expect(read({ read: (reader) => reader.readI64() }, bytes)).toBe(value);
    }

    expect(() => new BinaryWriter().writeI64(5 as unknown as bigint)).toThrow(RangeError);
  });

  it('should refuse integers beyond their kind', () => {
    const writer = new BinaryWriter();

    expect(() => writer.writeU16(65_536)).toThrow(RangeError);
    expect(() => writer.writeU64(2n ** 64n)).toThrow(RangeError);
    expect(() => writer.writeI64(2n ** 63n)).toThrow(RangeError);
    expect(() => writer.writeFixed64(-1n)).toThrow(RangeError);
    expect(() => read({ read: (reader) => reader.readU64() }, 'ffffffffffffffffff02')).toThrow(RangeError);
  });

  it('should zigzag signed integers', () => {
    const values = [-1n, 1n, -64n, 64n, -(2n ** 52n) - 3n].map((value) =>
      writeToHex((writer) => writer.writeI64(value))
    );

    expect(values.slice(0, 4)).toEqual(['01', '02', '7f', '8001']);
    expect(read({ read: (reader) => reader.readI64() }, values[4]!)).toBe(-(2n ** 52n) - 3n);
  });

  it('should refuse a text of more than one code point as a character', () => {
    expect(() => new BinaryWriter().writeChar('ab')).toThrow(RangeError);
    expect(() => new BinaryWriter().writeChar('\ud800')).toThrow(RangeError);
  });

  it('should write a length of several bytes in front of what it measures', () => {
    const writer = new BinaryWriter();

    writer.writeByte(0);
    writer.writeRaw(new Uint8Array(300).fill(7));
    writer.finishLength(0);

    const bytes = writer.getBytes();

    expect(encodeHex(bytes.subarray(0, 3))).toBe('ac0207');
    expect(bytes.length).toBe(302);
  });
});

describe('binary batches', () => {
  beforeEach(zeroRandomValues);

  afterEach(restoreMocksAndTimers);

  it('should post a notification as the crate does', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'adding' }));
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch as Uint8Array))).toEqual([fixtures[BATCH]]);
  });

  it('should alias the next batch of a connection as the crate does', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'adding' }));
    await settle();
    driver.postedBatches.splice(0);
    user.send(new client.Log({ text: 'adding' }));
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[ALIASED_BATCH]]);
  });

  it('should read the alias a batch of the crate announced', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();

    calculator.use(logger);
    driver.dispatch(decodeHex(fixtures[BATCH]!));
    driver.dispatch(decodeHex(fixtures[ALIASED_BATCH]!));
    await settle();
    expect(logger.loggedTexts).toEqual(['adding', 'adding']);
  });

  it('should read the frames of a batch of the crate', () => {
    const batch = decode(decodeHex(fixtures[BATCH]!));

    expect(batch.from).toBe(Role.Client);
    expect(batch.frames).toEqual([{ kind: 0, typeId: 0, id: undefined, body: fixtures.logBody }]);
  });

  it('should fail requests and close as the crate does', async () => {
    const { driver, calculator } = await createConnectedProvider();

    vi.spyOn(driver, 'defer').mockImplementation(() => undefined);
    calculator.use(new Decliner());

    const divide = writeToHex((writer) => new client.Divide({ dividend: 1n, divisor: 2n }).write(writer));

    driver.deliver(
      Role.Provider,
      CONNECTION,
      { kind: FrameKind.Message, typeId: 2, id: 0, body: divide },
      addFrame(1, 1n, 2n)
    );
    await new Promise((resolve) => setTimeout(resolve));
    calculator.close();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[FAILURE_BATCH]]);
  });

  it('should open as the crate does', async () => {
    const driver = new MemoryDriver();

    new member.MemberChannel(driver, new member.Credentials({ user: 'ada', token: 't0k' }), NO_CHECKS);
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[OPEN_BATCH]]);
  });

  it('should read the failures of a batch of the crate', async () => {
    const { driver, user } = await createConnectedClient();
    const declinedResponse = user.send(new client.Divide({ dividend: 1n, divisor: 2n }));
    const unhandledResponse = user.send(new client.Add({ a: 1n, b: 2n }));

    driver.dispatch(decodeHex(fixtures[FAILURE_BATCH]!));
    await expect(declinedResponse).rejects.toEqual(ChannelError.fail(client.DivisionFailure.Refusal));
    await expect(unhandledResponse).rejects.toEqual(ChannelError.reject(ErrorCode.UnhandledMessage));
    expect(user.closeReason).toBe(ErrorCode.ClosedChannel);
  });
});
