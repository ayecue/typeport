import { describe, expect, it } from 'vitest';

import { JsonReader, JsonValidationError } from '../src/index.js';
import { Level } from '@typeport/typecast-test-support/json/fill';
import { Reading } from '@typeport/typecast-test-support/json/gauge';
import { Ruler, Unit } from '@typeport/typecast-test-support/json/ruler';
import * as schema from '@typeport/typecast-test-support/json/shadowing';
import { convert, ruler, task } from './support/shadowing.js';
import { readValidatedValue } from '@typeport/typecast-test-support';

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
  ])('should convert %s', (_name, value, read: (reader: JsonReader) => unknown) => {
    expect(convert(value, read)).toEqual(value);
  });

  it('should use the imported classes and the global map', () => {
    expect(new schema.Map({ rulers: [] }).unit).toBe(Unit.Inch);
    expect(new schema.RangeError({ reading: null })).toBeInstanceOf(Ruler);
    expect(new schema.Record({}).levels).toBeInstanceOf(Map);
  });

  it('should use numeric infinities for defaults and explicit bounds', () => {
    const bounds = readValidatedValue(schema.Bounds.readJson, '{"sample":1}');

    expect(bounds.lower).toBe(-Infinity);
    expect(bounds.upper).toBe(Infinity);
    expect(bounds.sample).toBe(1);
  });

  it('should validate ranges when the schema declares infinity and number', () => {
    expect(() => readValidatedValue(schema.Uint8Array.readJson, '{"data":"","limit":1}')).toThrow(JsonValidationError);
    expect(() => readValidatedValue(schema.Uint8Array.readJson, '{"data":"AQ==","limit":4}')).toThrow(
      JsonValidationError
    );
  });
});
