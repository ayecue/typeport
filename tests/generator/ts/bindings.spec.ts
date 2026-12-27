import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { Unit } from '../../../libs/typecast/ts/typecast-binary/test/ruler.generated.js';

describe('generated unit bindings', () => {
  it('should encode the declared units in order', () => {
    const writer = new BinaryWriter();

    writer.writeLength(2);
    Unit.write(writer, Unit.Centimeter);
    Unit.write(writer, Unit.Inch);
    expect(writer.getBytes()).toEqual(Uint8Array.of(2, 0, 1));

    const folder = process.env.TYPEPORT_EXCHANGE;

    if (folder) writeFileSync(join(folder, 'typescript/units.bin'), writer.getBytes());

    const bytes = folder ? readFileSync(join(folder, 'units.dotnet.bin')) : Uint8Array.of(2, 0, 1);
    const reader = new BinaryReader(bytes);

    expect(reader.readLength()).toBe(2);
    expect(Unit.read(reader)).toBe(Unit.Centimeter);
    expect(Unit.read(reader)).toBe(Unit.Inch);
    reader.verifyEnd();
  });

  it('should reject an undeclared unit', () => {
    expect(() => Unit.read(new BinaryReader(Uint8Array.of(2)))).toThrow(new RangeError('no member 2 of `Unit`'));
  });
});
