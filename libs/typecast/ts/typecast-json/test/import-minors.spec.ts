import { describe, expect, it } from 'vitest';

import { JsonEncodeError, JsonEncodeFailure, JsonReader, JsonValue, JsonWriter } from '../src/index.js';
import { Gauge, Reading } from '@typeport/typecast-test-support/json/gauge';
import { Ruler, Unit } from '@typeport/typecast-test-support/json/ruler';

describe('a schema importing another at other minors', () => {
  it('checks enum keys and values at the effective minor', () => {
    const unit = JsonValue.createEnumeration<Unit>('Unit', () => Unit);
    const record = JsonValue.createMap(unit, JsonValue.bool);
    const entries = new Map([[Unit.Inch, true]]);
    const writer = new JsonWriter();
    const unavailable = new JsonEncodeError(JsonEncodeFailure.Unavailable);

    writer.minor = 0;
    expect(() => unit.write(writer, Unit.Inch)).toThrow(unavailable);
    expect(() => record.write(writer, entries)).toThrow(unavailable);
    writer.clear();
    JsonValue.createImport(record, [1]).write(writer, entries);
    expect(writer.getText()).toBe('{"Inch":true}');
    expect(writer.minor).toBe(0);
  });

  it('should write the imported types at the minor of their schema that the minor imports', () => {
    const gauge = new Gauge({
      ruler: new Ruler({ marks: 7 }),
      unit: Unit.Inch,
      reading: new Reading.Measured({ value: new Ruler({ marks: 9 }) })
    });
    const writer = new JsonWriter();

    writer.minor = 0;
    gauge.writeJson(writer);

    const text = writer.getText();

    expect(text).toBe(
      '{"ruler":{"length":10,"marks":7},"rulers":[],"unit":"Inch","reading":{"Measured":{"length":10,"marks":9}}}'
    );
    expect(writer.minor).toBe(0);
    expect(Gauge.readJson(JsonReader.parse(text)).ruler.marks).toBe(7);
  });
});
