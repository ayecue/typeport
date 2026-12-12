import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { describe, expect, it } from 'vitest';

import { Normalize } from '../measure.provider.generated.js';
import { Length, Unit } from '../units.generated.js';

describe('a protocol importing a schema', () => {
  it('should write an imported type at the minor of its schema that the protocol minor imports', () => {
    const normalize = new Normalize({ length: new Length({ value: 3, unit: Unit.Inch, precision: 2 }) });
    const writer = new BinaryWriter();

    writer.minor = 0;
    normalize.write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    expect(Normalize.read(reader).length).toEqual(normalize.length);
    expect(writer.minor).toBe(0);
  });
});
