import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter, EncodeError, EncodeFailure } from '@typeport/typecast-binary';
import { Ruler, Unit } from '../../../libs/typecast/ts/typecast-binary/test/ruler.generated.js';

describe('schema versions', () => {
  it.each([
    { minor: 0, expected: Uint8Array.of(0xac, 2), marks: 5 },
    { minor: 1, expected: Uint8Array.of(0xac, 2, 9), marks: 9 }
  ])('should restore the correct marks for minor $minor', ({ minor, expected, marks }) => {
    const writer = new BinaryWriter();

    writer.minor = minor;
    new Ruler({ length: 300, marks: 9 }).write(writer);
    expect(writer.getBytes()).toEqual(expected);

    const reader = new BinaryReader(expected);

    reader.minor = minor;

    const ruler = Ruler.read(reader);

    reader.verifyEnd();
    expect([ruler.length, ruler.marks]).toEqual([300, marks]);

    const folder = process.env.TYPEPORT_EXCHANGE;

    if (folder) writeFileSync(join(folder, `typescript/ruler-1.${minor}.bin`), writer.getBytes());

    const bytes = folder ? readFileSync(join(folder, `upgraded-1.${minor}.bin`)) : Uint8Array.of(0xac, 2, marks);
    const upgraded = new BinaryReader(bytes);

    upgraded.minor = 1;
    expect(Ruler.read(upgraded)).toStrictEqual(ruler);
    upgraded.verifyEnd();
  });

  it('should reject inches before minor one', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    expect(() => Unit.write(writer, Unit.Inch)).toThrow(new EncodeError(EncodeFailure.Unavailable));
  });
});
