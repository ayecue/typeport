import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter, EncodeError, EncodeFailure } from '@typeport/typecast-binary';
import { Ruler, Unit } from '@typeport/typecast-test-support/binary/ruler';

interface VersionsVector {
  readonly length: number;
  readonly marks: number;
  readonly minor0Bytes: readonly number[];
  readonly minor0RestoredMarks: number;
  readonly minor1Bytes: readonly number[];
  readonly minor1Marks: number;
}

const vector = (
  JSON.parse(readFileSync(resolve('tests/typedef/vectors/compatibility.json'), 'utf8')) as {
    readonly versions: VersionsVector;
  }
).versions;

describe('schema versions', () => {
  it.each([
    { minor: 0, expected: Uint8Array.from(vector.minor0Bytes), marks: vector.minor0RestoredMarks },
    { minor: 1, expected: Uint8Array.from(vector.minor1Bytes), marks: vector.minor1Marks }
  ])('should restore the correct marks for minor $minor', ({ minor, expected, marks }) => {
    const writer = new BinaryWriter();

    writer.minor = minor;
    new Ruler({ length: vector.length, marks: vector.marks }).write(writer);
    expect(writer.getBytes()).toEqual(expected);

    const reader = new BinaryReader(expected);

    reader.minor = minor;

    const ruler = Ruler.read(reader);

    reader.verifyEnd();
    expect([ruler.length, ruler.marks]).toEqual([vector.length, marks]);

    const folder = process.env.TYPEPORT_EXCHANGE;

    if (folder) writeFileSync(join(folder, `typescript/ruler-1.${minor}.bin`), writer.getBytes());

    const bytes = folder
      ? readFileSync(join(folder, `upgraded-1.${minor}.bin`))
      : Uint8Array.from([...vector.minor0Bytes, marks]);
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
