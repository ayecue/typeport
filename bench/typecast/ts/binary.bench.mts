import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { expect, test } from 'vitest';

import { LineLimits, Settings } from '../../../libs/typecast/ts/typecast-binary/test/declarations.generated.js';
import { decode, encode } from '../../../libs/typecast/ts/typecast-binary/test/support/codec.js';
import { createSettings } from '../../../libs/typecast/ts/typecast-json/test/support/values.js';
import { SIZES, TEXTS, countRounds, createBytes, createText, repeat } from './support/values.mjs';

const ITEM_COUNT = 4096;
const SETTINGS_ROUND_COUNT = 100;

test(`should write and read settings ${SETTINGS_ROUND_COUNT} times`, async ({ bench }) => {
  const { level, signal, levels, aliases, lineLimits, ratio } = createSettings();
  const settings = new Settings({
    level: Number(level),
    signal: Number(signal),
    levels: new Map([...levels].map(([key, value]) => [Number(key), Number(value)])),
    aliases,
    lineLimits: new LineLimits({ textPerLine: lineLimits?.textPerLine, tagsPerLine: lineLimits?.tagsPerLine }),
    ratio
  });
  const bytes = encode(settings).slice();
  const reusedWriter = new BinaryWriter();

  expect(decode(Settings.read, bytes)).toEqual(settings);

  await bench.compare(
    bench(
      'write',
      repeat(SETTINGS_ROUND_COUNT, () => {
        encode(settings);
      })
    ),
    bench(
      'write to a reused buffer',
      repeat(SETTINGS_ROUND_COUNT, () => {
        reusedWriter.reset();
        settings.write(reusedWriter);
      })
    ),
    bench(
      'read',
      repeat(SETTINGS_ROUND_COUNT, () => {
        decode(Settings.read, bytes);
      })
    )
  );
});

const texts = Object.entries(TEXTS).flatMap(([name, pattern]) =>
  SIZES.map((size) => ({ name, size, text: createText(pattern, size), rounds: countRounds(size) }))
);

test.for(texts)(
  'should write and read $name text of $size bytes $rounds times',
  async ({ text, rounds }, { bench }) => {
    const writer = new BinaryWriter();

    writer.writeString(text);

    const utf8 = writer.copyBytes();

    writer.reset();
    writer.writeUtf16Le(text);

    const utf16 = writer.copyBytes();

    expect(new BinaryReader(utf8).readString()).toBe(text);
    expect(new BinaryReader(utf16).readUtf16Le()).toBe(text);

    await bench.compare(
      bench(
        'write UTF-8',
        repeat(rounds, () => {
          writer.reset();
          writer.writeString(text);
        })
      ),
      bench(
        'read UTF-8',
        repeat(rounds, () => {
          new BinaryReader(utf8).readString();
        })
      ),
      bench(
        'write UTF-16',
        repeat(rounds, () => {
          writer.reset();
          writer.writeUtf16Le(text);
        })
      ),
      bench(
        'read UTF-16',
        repeat(rounds, () => {
          new BinaryReader(utf16).readUtf16Le();
        })
      )
    );
  }
);

test.for([
  {
    name: 'u32',
    values: Array.from({ length: ITEM_COUNT }, (_, index) => index * 7919),
    write: (writer: BinaryWriter, value: number) => writer.writeU32(value),
    read: (reader: BinaryReader) => reader.readU32()
  },
  {
    name: 'f64',
    values: Array.from({ length: ITEM_COUNT }, (_, index) => index * 1.1),
    write: (writer: BinaryWriter, value: number) => writer.writeF64(value),
    read: (reader: BinaryReader) => reader.readF64()
  }
])(`should write and read ${ITEM_COUNT} $name values`, async ({ values, write, read }, { bench }) => {
  const writer = new BinaryWriter();
  const writeList = () => {
    writer.reset();
    writer.writeLength(values.length);
    for (const value of values) write(writer, value);
  };

  const readList = (bytes: Uint8Array) => {
    const reader = new BinaryReader(bytes);

    return Array.from({ length: reader.readLength() }, () => read(reader));
  };

  writeList();

  const bytes = writer.copyBytes();

  expect(readList(bytes)).toEqual(values);

  await bench.compare(
    bench('write', writeList),
    bench('read', () => {
      readList(bytes);
    })
  );
});

test.for(SIZES.map((size) => ({ size, rounds: countRounds(size) })))(
  'should write and read $size bytes $rounds times',
  async ({ size, rounds }, { bench }) => {
    const value = createBytes(size);
    const writer = new BinaryWriter();

    writer.writeBytes(value);

    const bytes = writer.copyBytes();

    expect(new BinaryReader(bytes).readBytes()).toEqual(value);

    await bench.compare(
      bench(
        'write',
        repeat(rounds, () => {
          writer.reset();
          writer.writeBytes(value);
        })
      ),
      bench(
        'read',
        repeat(rounds, () => {
          new BinaryReader(bytes).readBytes();
        })
      )
    );
  }
);
