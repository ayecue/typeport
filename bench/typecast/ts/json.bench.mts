import { JsonReader, JsonValue, JsonWriter, type JsonValueCodec } from '@typeport/typecast-json';
import { expect, test } from 'vitest';

import { Settings } from '@typeport/typecast-test-support/json/declarations';
import { createSettings } from '@typeport/typecast-test-support';
import { SIZES, TEXTS, countRounds, createBytes, createText, repeat } from './support/values.mjs';

const ITEM_COUNT = 4096;

interface Sample<T = unknown> {
  readonly name: string;
  readonly codec: JsonValueCodec<T>;
  readonly value: T;
  readonly rounds: number;
}

const settingsCodec: JsonValueCodec<Settings> = {
  write: (writer, value) => value.writeJson(writer),
  read: Settings.readJson
};
const settings = createSettings();
const indices = Array.from({ length: ITEM_COUNT }, (_, index) => index);
const samples: Sample[] = [];

function addSample<T>(name: string, codec: JsonValueCodec<T>, value: T, rounds = 1): void {
  samples.push({ name, codec, value, rounds } as Sample);
}

addSample('settings', settingsCodec, settings, 100);
addSample('1000 settings', JsonValue.createList(settingsCodec), Array.from({ length: 1000 }, createSettings));

for (const [name, pattern] of Object.entries({
  ...TEXTS,
  source: '    let value = compute(input, 42);\n',
  escaped: 'a line\n"quoted"\t'
}))
  for (const size of SIZES)
    addSample(`${name} text of ${size} bytes`, JsonValue.string, createText(pattern, size), countRounds(size));

const f32Values = indices.map((item) => Math.fround(item + 1 / 3));
const f64Values = indices.map((item) => item * 1.1);
const u32Values = indices.map((item) => item * 7919);
const u64Values = indices.map((item) => BigInt(item) * 1_000_000_007n);

addSample(`${ITEM_COUNT} f32 values`, JsonValue.createList(JsonValue.f32), f32Values);
addSample(`${ITEM_COUNT} f64 values`, JsonValue.createList(JsonValue.f64), f64Values);
addSample(`${ITEM_COUNT} u32 values`, JsonValue.createList(JsonValue.u32), u32Values);
addSample(`${ITEM_COUNT} u64 values`, JsonValue.createList(JsonValue.u64), u64Values);

for (const size of SIZES) addSample(`${size} bytes`, JsonValue.bytes, createBytes(size), countRounds(size));

test.for(samples)('should write and read $name as JSON $rounds times', async ({ codec, value, rounds }, { bench }) => {
  const write = () => {
    const writer = new JsonWriter();

    codec.write(writer, value);

    return writer.getText();
  };

  const text = write();

  expect(codec.read(JsonReader.parse(text))).toEqual(value);

  await bench.compare(
    bench('write', repeat(rounds, write)),
    bench(
      'read',
      repeat(rounds, () => codec.read(JsonReader.parse(text)))
    ),
    bench(
      'read and validate',
      repeat(rounds, () => codec.read(JsonReader.parse(text, { validates: true })))
    ),
    // The platform's own JSON without schema checks, as a lower bound.
    bench(
      'JSON.parse',
      repeat(rounds, () => JSON.parse(text))
    )
  );
});
