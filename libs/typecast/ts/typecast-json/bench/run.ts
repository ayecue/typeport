import { bench, group, run, summary } from 'mitata';

import { JsonReader, JsonValue, JsonWriter, type JsonValueCodec } from '../src/index.js';
import { Settings } from '../test/declarations.generated.js';
import { createSettings } from '../test/support/values.js';

const filters = process.argv.slice(2).map((filter) => filter.toLowerCase());

function benchValue<T>(name: string, codec: JsonValueCodec<T>, value: T): void {
  if (filters.length > 0 && !filters.some((filter) => name.toLowerCase().includes(filter))) return;

  const write = () => {
    const writer = new JsonWriter();

    codec.write(writer, value);

    return writer.getText();
  };

  const text = write();
  const read = () => codec.read(JsonReader.parse(text));

  group(name, () => {
    summary(() => {
      bench('write', write);
      bench('read', read);
      // The platform's own JSON without schema checks, as a lower bound.
      bench('JSON.parse', () => JSON.parse(text) as unknown);
    });
  });
}

const settingsCodec: JsonValueCodec<Settings> = {
  write: (writer, value) => value.writeJson(writer),
  read: Settings.readJson
};
const indices = Array.from({ length: 4096 }, (_, index) => index);

benchValue('settings', settingsCodec, createSettings());
benchValue('settings x1000', JsonValue.createList(settingsCodec), Array.from({ length: 1000 }, createSettings));

for (const [name, pattern] of [
  ['ascii', 'abcdefgh'],
  ['multilingual', 'abé東🙂'],
  ['escaped', 'a line\n"quoted"\t']
] as const) {
  for (const size of [16, 1 << 10, 1 << 20])
    benchValue(`string ${name}/${size}`, JsonValue.string, pattern.repeat(size / pattern.length));
}

benchValue(
  'f32 x4096',
  JsonValue.createList(JsonValue.f32),
  indices.map((item) => Math.fround(item + 1 / 3))
);
benchValue(
  'f64 x4096',
  JsonValue.createList(JsonValue.f64),
  indices.map((item) => item * 1.1)
);
benchValue(
  'u32 x4096',
  JsonValue.createList(JsonValue.u32),
  indices.map((item) => item * 7919)
);

for (const size of [32, 1 << 10, 1 << 20])
  benchValue(
    `bytes/${size}`,
    JsonValue.bytes,
    Uint8Array.from({ length: size }, (_, index) => index)
  );

await run();
