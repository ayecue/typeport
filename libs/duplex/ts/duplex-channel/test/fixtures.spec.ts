import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { Ajv2020 } from 'ajv/dist/2020.js';
import { afterEach, beforeEach, describe, expect, inject, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';

import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import { DivisionFailure, Phase } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  DefaultLayout,
  Example,
  GREETING,
  PRECISION,
  Shape,
  Signal
} from '@typeport/duplex-test-support/fixtures/layouts';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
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
} from '@typeport/duplex-test-support/harness/channel';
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
import {
  decode,
  encode,
  encodeHex,
  decodeHex,
  encodeSlices,
  TestAliasTable,
  writeToHex
} from '@typeport/duplex-test-support/harness/frames';

describe('defaults', () => {
  it('should apply struct field defaults', () => {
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

  it('should default fields omitted by older minor versions', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    new DefaultLayout({ level: 1, precision: 4 }).write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    const read = DefaultLayout.read(reader);

    expect([read.level, read.precision]).toEqual([7, 4]);
  });

  it('should match rust encoding of minor 0 defaults', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    new DefaultLayout({}).write(writer);
    expect(encodeHex(writer.getBytes())).toBe(fixtures[DEFAULTS_OF_MINOR_0]);
  });
});

describe('binary layouts', () => {
  it.each(layouts)('should match the rust binary layout for %s', (name, value, layout) => {
    const bytes = writeToHex((writer) => value.write(writer));

    expect(bytes).toBe(fixtures[name]);
    expect(read(layout, bytes)).toEqual(value);
  });

  it('should match rust message body encoding', () => {
    const encodedBodies = Object.entries(bodies).map(([name, body]) => [name, body()]);

    for (const [name, body] of encodedBodies) expect(body, name).toBe(fixtures[name!]);
  });

  it('should validate binary fixtures against the schema', () => {
    const schema = JSON.parse(readFileSync(join(inject('tests'), 'schema/binary.schema.json'), 'utf8'));
    const validate = new Ajv2020().compile(schema);
    const valid = validate(fixtures);

    expect(validate.errors ?? []).toEqual([]);
    expect(valid).toBe(true);
  });

  it('should reject unpaired surrogates during encoding', () => {
    const writer = new BinaryWriter();
    const writeText = () => writer.writeString('a\ud800b');

    expect(writeText).toThrow(TypeError);
  });

  it('should reject invalid UTF-8 during decoding', () => {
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

  it('should decode present absent and null optional fields', () => {
    const notes = ['progressBody', 'progressAbsentBody', 'progressNullBody'].map(
      (name) => read(provider.Progress, fixtures[name]!).note
    );

    expect(notes).toEqual(['almost', undefined, null]);
  });

  it('should reject the double underscore proto record key', () => {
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

  it('should reject unused field flags', () => {
    const readExample = () => read(Example, '020000');

    expect(readExample).toThrow('invalid flags');
  });

  it('should reject unknown variant and member indices', () => {
    const readVariant = () => read(Shape, '03');
    const readMember = () => read({ read: (reader) => Phase.read(reader) }, '03');

    expect(readVariant).toThrow('no variant 3 of `Shape`');
    expect(readMember).toThrow('no member 3 of `Phase`');
  });

  it('should encode dense member ordinals and reject unknown ordinals', () => {
    const bytes = writeToHex((writer) => Signal.write(writer, Signal.Kill));
    const readUnknownMember = () => read({ read: (reader) => Signal.read(reader) }, '03');

    expect(bytes).toBe('02');
    expect(readUnknownMember).toThrow('no member 3 of `Signal`');
  });

  it('should match rust 64 bit integer round trips', () => {
    const extremes: [string, (writer: BinaryWriter) => void, (reader: BinaryReader) => bigint, bigint][] = [
      ['ffffffffffffffffff', (writer) => writer.writeU64(2n ** 64n - 1n), (reader) => reader.readU64(), 2n ** 64n - 1n],
      ['ffffffffffffffffff', (writer) => writer.writeI64(-(2n ** 63n)), (reader) => reader.readI64(), -(2n ** 63n)],
      ['fffeffffffffffffff', (writer) => writer.writeI64(2n ** 63n - 1n), (reader) => reader.readI64(), 2n ** 63n - 1n],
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

  it('should round trip 64 bit integers across the safe integer boundary', () => {
    const zigzag = (value: bigint) => (value < 0n ? -value * 2n - 1n : value * 2n);
    const encodeVaruint = (value: bigint) => {
      if (value < 128n) return Number(value).toString(16).padStart(2, '0');

      let tail = 1;

      while (tail < 7 && value >= 1n << BigInt(7 * (tail + 1))) tail++;
      if (value >= 1n << 56n) tail = 8;
      else if (value >= 1n << 49n) tail = 7;

      const bytes: number[] = [];

      if (tail === 8) {
        bytes.push(0xff);
        for (let i = 0; i < 8; i++) bytes.push(Number((value >> BigInt(i * 8)) & 0xffn));
      } else if (tail === 7) {
        bytes.push(0xfe);
        for (let i = 0; i < 7; i++) bytes.push(Number((value >> BigInt(i * 8)) & 0xffn));
      } else {
        const lowBits = 7 - tail;
        const prefix = (0xff << (8 - tail)) & 0xff;

        bytes.push(prefix | Number(value & ((1n << BigInt(lowBits)) - 1n)));

        let rem = value >> BigInt(lowBits);

        for (let i = 0; i < tail; i++) {
          bytes.push(Number(rem & 0xffn));
          rem >>= 8n;
        }
      }

      return bytes.map((b) => b.toString(16).padStart(2, '0')).join('');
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

  it('should reject integers outside their type range', () => {
    const writer = new BinaryWriter();

    expect(() => writer.writeU16(65_536)).toThrow(RangeError);
    expect(() => writer.writeU64(2n ** 64n)).toThrow(RangeError);
    expect(() => writer.writeI64(2n ** 63n)).toThrow(RangeError);
    expect(() => writer.writeFixed64(-1n)).toThrow(RangeError);
    expect(() => read({ read: (reader) => reader.readU64() }, '8000')).toThrow(RangeError);
  });

  it('should zigzag encode signed integers', () => {
    const values = [-1n, 1n, -64n, 64n, -(2n ** 52n) - 3n].map((value) =>
      writeToHex((writer) => writer.writeI64(value))
    );

    expect(values.slice(0, 4)).toEqual(['01', '02', '7f', '8002']);
    expect(read({ read: (reader) => reader.readI64() }, values[4]!)).toBe(-(2n ** 52n) - 3n);
  });

  it('should reject characters with multiple code points', () => {
    expect(() => new BinaryWriter().writeChar('ab')).toThrow(RangeError);
    expect(() => new BinaryWriter().writeChar('\ud800')).toThrow(RangeError);
  });

  it('should encode multibyte length prefixes', () => {
    const writer = new BinaryWriter();

    writer.writeByte(0);
    writer.writeRaw(new Uint8Array(300).fill(7));
    writer.finishLength(0);

    const bytes = writer.getBytes();

    expect(encodeHex(bytes.subarray(0, 3))).toBe('ac0407');
    expect(bytes.length).toBe(302);
  });
});

describe('binary batches', () => {
  beforeEach(zeroRandomValues);

  afterEach(restoreMocksAndTimers);

  it('should match the rust notification batch', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'adding' }));
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch as Uint8Array))).toEqual([fixtures[BATCH]]);
  });

  it('should match rust connection aliasing on the next batch', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'adding' }));
    await settle();
    driver.postedBatches.splice(0);
    user.send(new client.Log({ text: 'adding' }));
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[ALIASED_BATCH]]);
  });

  it('should resolve connection aliases announced by rust batches', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();

    calculator.use(logger);
    driver.dispatch(decodeHex(fixtures[BATCH]!));
    driver.dispatch(decodeHex(fixtures[ALIASED_BATCH]!));
    await settle();
    expect(logger.loggedTexts).toEqual(['adding', 'adding']);
  });

  it('should decode frames from a rust batch', () => {
    const batch = decode(decodeHex(fixtures[BATCH]!));

    expect(batch.from).toBe(Role.Client);
    expect(batch.frames).toEqual([{ kind: 0, typeId: 0, id: undefined, body: fixtures.logBody }]);
  });

  it('should match the rust route announcement and alias bytes', () => {
    const aliases = new TestAliasTable();
    const bytes = decodeHex(`8000${fixtures.logBody}`);
    const route = { channel: client.Calculation.channelId, from: Role.Client, connection: CONNECTION };
    const announcement = encodeSlices([{ route, alias: 1, bytes }]);
    const reference = encodeSlices([{ alias: 1, bytes }]);

    expect(encodeHex(announcement)).toBe(fixtures[BATCH]);
    expect(encodeHex(reference)).toBe(fixtures[ALIASED_BATCH]);

    const original = aliases.read(announcement);

    expect(original).toEqual([
      { ...route, frames: [{ kind: FrameKind.Message, typeId: 0, id: undefined, body: fixtures.logBody }] }
    ]);
    expect(aliases.read(reference)).toEqual(original);
  });

  it('should encode the rust open batch without an alias', () => {
    const bytes = decodeHex(fixtures[OPEN_BATCH]!);

    expect(encode(decode(bytes))).toEqual(bytes);
  });

  it('should match the rust request failure and close batch', async () => {
    const { scheduler, driver, calculator } = await createConnectedProvider();

    vi.spyOn(scheduler, 'defer').mockImplementation(() => undefined);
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

  it('should match the rust open batch', async () => {
    const driver = new MemoryDriver();

    new member.MemberChannel(startTransport(driver), {
      ...NO_CHECKS,
      open: new member.Credentials({ user: 'ada', token: 't0k' })
    });
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[OPEN_BATCH]]);
  });

  it('should decode request failures and close from a rust batch', async () => {
    const { driver, user } = await createConnectedClient();
    const declinedResponse = user.send(new client.Divide({ dividend: 1n, divisor: 2n }));
    const unhandledResponse = user.send(new client.Add({ a: 1n, b: 2n }));

    driver.dispatch(decodeHex(fixtures[FAILURE_BATCH]!));
    await expect(declinedResponse).rejects.toEqual(ChannelError.fail(client.DivisionFailure.Refusal));
    await expect(unhandledResponse).rejects.toEqual(ChannelError.reject(ErrorCode.UnhandledMessage));
    expect(user.closeReason).toBe(ErrorCode.ClosedChannel);
  });
});
