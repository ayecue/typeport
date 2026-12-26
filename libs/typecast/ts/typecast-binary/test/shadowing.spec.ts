import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '../src/index.js';
import { Level, Task } from './fill.generated.js';
import { Reading } from './gauge.generated.js';
import { Ruler, Unit } from './ruler.generated.js';
import * as schema from './shadowing.generated.js';

function convert<T>(value: { write(writer: BinaryWriter): void }, read: (reader: BinaryReader) => T): T {
  const writer = new BinaryWriter();

  writer.validate(true);
  value.write(writer);

  const reader = new BinaryReader(writer.getBytes());

  reader.validates = true;

  const decoded = read(reader);

  reader.verifyEnd();

  return decoded;
}

const ruler = new Ruler({ length: 3, marks: 7 });
const task = new Task({ client: 'client', level: Level.High, owner: 'owner', priority: 1, retries: 2 });

describe('a schema whose import aliases and types have the names of locals and globals', () => {
  it.each([
    ['Map', new schema.Map({ rulers: [ruler] }), schema.Map.read],
    ['Uint8Array', new schema.Uint8Array({ data: new Uint8Array([1, 2]), limit: -1.5 }), schema.Uint8Array.read],
    ['Object', new schema.Object({ counts: { first: 1 } }), schema.Object.read],
    ['Record', new schema.Record({ levels: new Map([[Level.High, task]]) }), schema.Record.read],
    [
      'RangeError',
      new schema.RangeError({ length: 1, marks: 2, reading: new Reading.Measured({ value: ruler }) }),
      schema.RangeError.read
    ],
    ['ReadonlyArray', new schema.ReadonlyArray({ level: Level.High }), schema.ReadonlyArray.read],
    ['Infinity.Ruler', new schema.Infinity.Ruler({ value: ruler }), schema.Infinity.read],
    ['Infinity.Task', new schema.Infinity.Task({ task }), schema.Infinity.read]
  ])('should_convert_%s', (_name, value, read: (reader: BinaryReader) => unknown) => {
    expect(convert(value, read)).toEqual(value);
  });

  it('should_use_the_imported_classes_and_the_global_map', () => {
    expect(new schema.Map({ rulers: [] }).unit).toBe(Unit.Inch);
    expect(new schema.RangeError({ reading: null })).toBeInstanceOf(Ruler);
    expect(new schema.Record({}).levels).toBeInstanceOf(Map);
  });

  it('should_use_numeric_infinities_for_defaults_and_explicit_bounds', () => {
    const bounds = new schema.Bounds({ sample: 1 });

    expect(bounds.lower).toBe(-Infinity);
    expect(bounds.upper).toBe(Infinity);
    expect(convert(bounds, schema.Bounds.read)).toEqual(bounds);
  });

  it('should_throw_the_global_range_error_for_unknown_variants_and_members', () => {
    const writer = new BinaryWriter();

    writer.writeU32(9);

    const bytes = writer.getBytes();

    expect(() => schema.Infinity.read(new BinaryReader(bytes))).toThrow(RangeError);
    expect(() => schema.ReadonlyMap.read(new BinaryReader(bytes))).toThrow(RangeError);
  });
});
