import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { Requirement } from '@typeport/typedef-core';
import { TextSample } from '@typeport/typecast-test-support/binary/strings';

interface StringCase {
  readonly name: string;
  readonly body: string;
  readonly failure: string | null;
}

function parseRequirement(name: string | null): Requirement | undefined {
  switch (name) {
    case null:
      return undefined;
    case 'minLength':
      return Requirement.MinLength;
    case 'maxLength':
      return Requirement.MaxLength;
    case 'pattern':
      return Requirement.Pattern;
    default:
      throw new Error(`Unknown requirement: ${name}`);
  }
}

const cases = (
  JSON.parse(readFileSync(resolve('tests/typecast/vectors/compatibility.json'), 'utf8')) as {
    readonly strings: readonly StringCase[];
  }
).strings.map((entry) => ({ ...entry, requirement: parseRequirement(entry.failure) }));

describe('UTF-16 string validation', () => {
  it.each(cases)('should validate UTF-16 fields by UTF-8 length and pattern $name', ({ name, body, requirement }) => {
    const sample = new TextSample({ title: 'é', body, labels: { 東: ['🙂'] }, lines: [null, 'λ'], suffix: 'Z' });
    const writer = new BinaryWriter();

    sample.write(writer);

    const folder = process.env.TYPEPORT_EXCHANGE;
    const bytes = folder ? new Uint8Array(readFileSync(join(folder, `${name}.dotnet.bin`))) : writer.getBytes();
    const reader = new BinaryReader(bytes);

    expect(writer.getBytes()).toEqual(bytes);
    expect(TextSample.read(reader)).toEqual(sample);
    reader.verifyEnd();

    const validator = new BinaryReader(bytes);

    validator.validates = true;
    if (requirement === undefined) {
      expect(TextSample.read(validator)).toEqual(sample);
      validator.verifyEnd();
    } else {
      expect(() => TextSample.read(validator)).toThrow(
        expect.objectContaining({ name: 'ValidationError', requirement, path: [1] })
      );
    }

    if (!folder) return;
    writeFileSync(join(folder, `typescript/${name}.bin`), writer.getBytes());
  });
});
