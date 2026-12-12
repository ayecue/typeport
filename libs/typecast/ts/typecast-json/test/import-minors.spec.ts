import { describe, expect, it } from 'vitest';

import { JsonReader, JsonWriter } from '../src/index.js';
import { Gauge, Reading } from './gauge.generated.js';
import { Ruler, Unit } from './ruler.generated.js';

describe('a schema importing another at other minors', () => {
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
