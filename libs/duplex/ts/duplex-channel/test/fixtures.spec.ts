import { startTransport } from './support/transport.js';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

import { Ajv2020 } from 'ajv/dist/2020.js';
import { afterEach, beforeEach, describe, expect, inject, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';

import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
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
import { decode, encode, encodeHex, decodeHex, encodeSlices, TestAliasTable, writeToHex } from './support/frames.js';

describe('defaults', () => {
  it('should_apply_struct_field_defaults', () => {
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

  it('should_default_fields_omitted_by_older_minor_versions', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    new DefaultLayout({ level: 1, precision: 4 }).write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    const read = DefaultLayout.read(reader);

    expect([read.level, read.precision]).toEqual([7, 4]);
  });

  it('should_match_rust_encoding_of_minor_0_defaults', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    new DefaultLayout({}).write(writer);
    expect(encodeHex(writer.getBytes())).toBe(fixtures[DEFAULTS_OF_MINOR_0]);
  });
});

describe('binary layouts', () => {
  it.each(layouts)('should_match_the_rust_binary_layout_for_%s', (name, value, layout) => {
    const bytes = writeToHex((writer) => value.write(writer));

    expect(bytes).toBe(fixtures[name]);
    expect(read(layout, bytes)).toEqual(value);
  });

  it('should_match_rust_message_body_encoding', () => {
    const encodedBodies = Object.entries(bodies).map(([name, body]) => [name, body()]);

    for (const [name, body] of encodedBodies) expect(body, name).toBe(fixtures[name!]);
  });

  it('should_validate_binary_fixtures_against_the_schema', () => {
    const schema = JSON.parse(readFileSync(join(inject('duplex'), 'schema/binary.schema.json'), 'utf8'));
    const validate = new Ajv2020().compile(schema);
    const valid = validate(fixtures);

    expect(validate.errors ?? []).toEqual([]);
    expect(valid).toBe(true);
  });

  it('should_reject_unpaired_surrogates_during_encoding', () => {
    const writer = new BinaryWriter();
    const writeText = () => writer.writeString('a\ud800b');

    expect(writeText).toThrow(TypeError);
  });

  it('should_reject_invalid_utf8_during_decoding', () => {
    const reader = new BinaryReader(decodeHex(fixtures[MALFORMED_TEXT_BODY]!));
    const readLog = () => client.Log.read(reader);

    expect(readLog).toThrow();
  });

  it('should_cover_every_binary_fixture', () => {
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

  it('should_decode_present_absent_and_null_optional_fields', () => {
    const notes = ['progressBody', 'progressAbsentBody', 'progressNullBody'].map(
      (name) => read(provider.Progress, fixtures[name]!).note
    );

    expect(notes).toEqual(['almost', undefined, null]);
  });

  it('should_reject_the_double_underscore_proto_record_key', () => {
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

  it('should_reject_unused_field_flags', () => {
    const readExample = () => read(Example, '020000');

    expect(readExample).toThrow('invalid flags');
  });

  it('should_reject_unknown_variant_and_member_indices', () => {
    const readVariant = () => read(Shape, '03');
    const readMember = () => read({ read: (reader) => Phase.read(reader) }, '03');

    expect(readVariant).toThrow('no variant 3 of `Shape`');
    expect(readMember).toThrow('no member 3 of `Phase`');
  });

  it('should_encode_declared_member_values_and_reject_unknown_values', () => {
    const bytes = writeToHex((writer) => Signal.write(writer, Signal.Kill));
    const readUnknownMember = () => read({ read: (reader) => Signal.read(reader) }, '03');

    expect(bytes).toBe('09');
    expect(readUnknownMember).toThrow('no member 3 of `Signal`');
  });

  it('should_match_rust_64_bit_integer_round_trips', () => {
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

  it('should_round_trip_64_bit_integers_across_the_safe_integer_boundary', () => {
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

  it('should_reject_integers_outside_their_type_range', () => {
    const writer = new BinaryWriter();

    expect(() => writer.writeU16(65_536)).toThrow(RangeError);
    expect(() => writer.writeU64(2n ** 64n)).toThrow(RangeError);
    expect(() => writer.writeI64(2n ** 63n)).toThrow(RangeError);
    expect(() => writer.writeFixed64(-1n)).toThrow(RangeError);
    expect(() => read({ read: (reader) => reader.readU64() }, 'ffffffffffffffffff02')).toThrow(RangeError);
  });

  it('should_zigzag_encode_signed_integers', () => {
    const values = [-1n, 1n, -64n, 64n, -(2n ** 52n) - 3n].map((value) =>
      writeToHex((writer) => writer.writeI64(value))
    );

    expect(values.slice(0, 4)).toEqual(['01', '02', '7f', '8001']);
    expect(read({ read: (reader) => reader.readI64() }, values[4]!)).toBe(-(2n ** 52n) - 3n);
  });

  it('should_reject_characters_with_multiple_code_points', () => {
    expect(() => new BinaryWriter().writeChar('ab')).toThrow(RangeError);
    expect(() => new BinaryWriter().writeChar('\ud800')).toThrow(RangeError);
  });

  it('should_encode_multibyte_length_prefixes', () => {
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

  it('should_match_the_rust_notification_batch', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'adding' }));
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch as Uint8Array))).toEqual([fixtures[BATCH]]);
  });

  it('should_match_rust_connection_aliasing_on_the_next_batch', async () => {
    const { driver, user } = await createConnectedClient();

    user.send(new client.Log({ text: 'adding' }));
    await settle();
    driver.postedBatches.splice(0);
    user.send(new client.Log({ text: 'adding' }));
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[ALIASED_BATCH]]);
  });

  it('should_resolve_connection_aliases_announced_by_rust_batches', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const logger = new Logger();

    calculator.use(logger);
    driver.dispatch(decodeHex(fixtures[BATCH]!));
    driver.dispatch(decodeHex(fixtures[ALIASED_BATCH]!));
    await settle();
    expect(logger.loggedTexts).toEqual(['adding', 'adding']);
  });

  it('should_decode_frames_from_a_rust_batch', () => {
    const batch = decode(decodeHex(fixtures[BATCH]!));

    expect(batch.from).toBe(Role.Client);
    expect(batch.frames).toEqual([{ kind: 0, typeId: 0, id: undefined, body: fixtures.logBody }]);
  });

  it('should_match_the_rust_route_announcement_and_alias_bytes', () => {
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

  it('should_encode_the_rust_open_batch_without_an_alias', () => {
    const bytes = decodeHex(fixtures[OPEN_BATCH]!);

    expect(encode(decode(bytes))).toEqual(bytes);
  });

  it('should_match_the_rust_request_failure_and_close_batch', async () => {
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

  it('should_match_the_rust_open_batch', async () => {
    const driver = new MemoryDriver();

    new member.MemberChannel(startTransport(driver), {
      ...NO_CHECKS,
      open: new member.Credentials({ user: 'ada', token: 't0k' })
    });
    await settle();
    expect(driver.postedBatches.map((postedBatch) => encodeHex(postedBatch))).toEqual([fixtures[OPEN_BATCH]]);
  });

  it('should_decode_request_failures_and_close_from_a_rust_batch', async () => {
    const { driver, user } = await createConnectedClient();
    const declinedResponse = user.send(new client.Divide({ dividend: 1n, divisor: 2n }));
    const unhandledResponse = user.send(new client.Add({ a: 1n, b: 2n }));

    driver.dispatch(decodeHex(fixtures[FAILURE_BATCH]!));
    await expect(declinedResponse).rejects.toEqual(ChannelError.fail(client.DivisionFailure.Refusal));
    await expect(unhandledResponse).rejects.toEqual(ChannelError.reject(ErrorCode.UnhandledMessage));
    expect(user.closeReason).toBe(ErrorCode.ClosedChannel);
  });
});
