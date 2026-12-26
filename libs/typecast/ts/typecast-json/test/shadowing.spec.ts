import { describe, expect, it } from 'vitest';

import { JsonReader, JsonValidationError } from '../src/index.js';
import { Level, Task } from './fill.generated.js';
import { Reading } from './gauge.generated.js';
import { Ruler, Unit } from './ruler.generated.js';
import * as schema from './shadowing.generated.js';
import { readValidatedValue, writeText } from './support/values.js';

function convert<T>(value: Parameters<typeof writeText>[0], read: (reader: JsonReader) => T): T {
  return readValidatedValue(read, writeText(value));
}

const ruler = new Ruler({ length: 3, marks: 7 });
const task = new Task({ client: 'client', level: Level.High, owner: 'owner', priority: 1, retries: 2 });

describe('a schema whose import aliases and types have the names of locals and globals', () => {
  it.each([
    ['Map', new schema.Map({ rulers: [ruler] }), schema.Map.readJson],
    ['Uint8Array', new schema.Uint8Array({ data: new Uint8Array([1, 2]), limit: -1.5 }), schema.Uint8Array.readJson],
    ['Object', new schema.Object({ counts: { first: 1 } }), schema.Object.readJson],
    ['Record', new schema.Record({ levels: new Map([[Level.High, task]]) }), schema.Record.readJson],
    [
      'RangeError',
      new schema.RangeError({ length: 1, marks: 2, reading: new Reading.Measured({ value: ruler }) }),
      schema.RangeError.readJson
    ],
    ['ReadonlyArray', new schema.ReadonlyArray({ level: Level.High }), schema.ReadonlyArray.readJson],
    ['Infinity.Ruler', new schema.Infinity.Ruler({ value: ruler }), schema.Infinity.readJson],
    ['Infinity.Task', new schema.Infinity.Task({ task }), schema.Infinity.readJson]
  ])('should_convert_%s', (_name, value, read: (reader: JsonReader) => unknown) => {
    expect(convert(value, read)).toEqual(value);
  });

  it('should_use_the_imported_classes_and_the_global_map', () => {
    expect(new schema.Map({ rulers: [] }).unit).toBe(Unit.Inch);
    expect(new schema.RangeError({ reading: null })).toBeInstanceOf(Ruler);
    expect(new schema.Record({}).levels).toBeInstanceOf(Map);
  });

  it('should_use_numeric_infinities_for_defaults_and_explicit_bounds', () => {
    const bounds = readValidatedValue(schema.Bounds.readJson, '{"sample":1}');

    expect(bounds.lower).toBe(-Infinity);
    expect(bounds.upper).toBe(Infinity);
    expect(bounds.sample).toBe(1);
  });

  it('should_validate_ranges_when_the_schema_declares_infinity_and_number', () => {
    expect(() => readValidatedValue(schema.Uint8Array.readJson, '{"data":"","limit":1}')).toThrow(JsonValidationError);
    expect(() => readValidatedValue(schema.Uint8Array.readJson, '{"data":"AQ==","limit":4}')).toThrow(
      JsonValidationError
    );
  });
});
