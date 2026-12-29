import { JsonReader, JsonWriter, type JsonValueCodec } from '@typeport/typecast-json';
import { Level, LineLimits, Settings, Signal } from '../json/declarations.generated.js';

export function writeText(value: { writeJson(writer: JsonWriter): void }): string {
  const writer = new JsonWriter();

  value.writeJson(writer);

  return writer.getText();
}

export function writeValue<T>(codec: JsonValueCodec<T>, value: T): string {
  const writer = new JsonWriter();

  codec.write(writer, value);

  return writer.getText();
}

export function readValidatedValue<T>(read: (reader: JsonReader) => T, text: string): T {
  return read(JsonReader.parse(text, { validates: true }));
}

export function createSettings(): Settings {
  return new Settings({
    level: Level.Warning,
    signal: Signal.Hang,
    levels: new Map([
      [Level.Info, Signal.Hang],
      [Level.Error, Signal.Kill]
    ]),
    aliases: { ls: ['dir'] },
    lineLimits: new LineLimits({ textPerLine: 80, tagsPerLine: 12 }),
    ratio: -0.25
  });
}

export function encodeText(text: string): Uint8Array {
  return new TextEncoder().encode(text);
}
