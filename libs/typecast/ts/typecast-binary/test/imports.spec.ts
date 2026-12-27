import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '../src/index.js';
import { Gauge, Reading } from '@typeport/typecast-test-support/binary/gauge';
import { Ruler, Unit } from '@typeport/typecast-test-support/binary/ruler';

describe('a schema importing another at other minors', () => {
  it('should write and read the imported types at the minor of their schema that the minor imports', () => {
    const gauge = new Gauge({
      ruler: new Ruler({ length: 3, marks: 7 }),
      rulers: [new Ruler({ marks: 2 })],
      unit: Unit.Inch,
      reading: new Reading.Measured({ value: new Ruler({ marks: 9 }) })
    });
    const writer = new BinaryWriter();

    writer.minor = 0;
    gauge.write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    const decodedGauge = Gauge.read(reader);

    reader.verifyEnd();
    expect([decodedGauge.ruler.marks, decodedGauge.rulers[0]?.marks, decodedGauge.unit, decodedGauge.label]).toEqual([
      7,
      2,
      Unit.Inch,
      'gauge'
    ]);
    expect((decodedGauge.reading as Reading.Measured).value.marks).toBe(9);
    expect([writer.minor, reader.minor]).toEqual([0, 0]);
  });
});
