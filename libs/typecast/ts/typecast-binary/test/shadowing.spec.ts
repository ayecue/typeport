import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '../src/index.js';
import { Level } from '@typeport/typecast-test-support/binary/fill';
import { Reading } from '@typeport/typecast-test-support/binary/gauge';
import { Ruler, Unit } from '@typeport/typecast-test-support/binary/ruler';
import * as schema from '@typeport/typecast-test-support/binary/shadowing';
import { convert, ruler, task } from './support/shadowing.js';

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
  ])('should convert %s', (_name, value, read: (reader: BinaryReader) => unknown) => {
    expect(convert(value, read)).toEqual(value);
  });

  it('should use the imported classes and the global map', () => {
    expect(new schema.Map({ rulers: [] }).unit).toBe(Unit.Inch);
    expect(new schema.RangeError({ reading: null })).toBeInstanceOf(Ruler);
    expect(new schema.Record({}).levels).toBeInstanceOf(Map);
  });

  it('should use numeric infinities for defaults and explicit bounds', () => {
    const bounds = new schema.Bounds({ sample: 1 });

    expect(bounds.lower).toBe(-Infinity);
    expect(bounds.upper).toBe(Infinity);
    expect(convert(bounds, schema.Bounds.read)).toEqual(bounds);
  });

  it('should throw the global range error for unknown variants and members', () => {
    const writer = new BinaryWriter();

    writer.writeU32(9);

    const bytes = writer.getBytes();

    expect(() => schema.Infinity.read(new BinaryReader(bytes))).toThrow(RangeError);
    expect(() => schema.ReadonlyMap.read(new BinaryReader(bytes))).toThrow(RangeError);
  });
});
