import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { Requirement } from '@typeport/typedef-core';
import { TextSample } from '../../../libs/typecast/ts/typecast-binary/test/strings.generated.js';

describe('UTF-16 string validation', () => {
  it.each([
    { name: 'limit', body: '東🙂a' },
    { name: 'bom', body: '\ufeff🙂' },
    { name: 'empty', body: '', failure: Requirement.MinLength },
    { name: 'long', body: '東東東', failure: Requirement.MaxLength },
    { name: 'newline', body: '\n', failure: Requirement.Pattern }
  ])('should validate UTF-16 fields by UTF-8 length and pattern $name', ({ name, body, failure }) => {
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
    if (failure === undefined) {
      expect(TextSample.read(validator)).toEqual(sample);
      validator.verifyEnd();
    } else {
      expect(() => TextSample.read(validator)).toThrow(
        expect.objectContaining({ name: 'ValidationError', requirement: failure, path: [1] })
      );
    }

    if (!folder) return;
    writeFileSync(join(folder, `typescript/${name}.bin`), writer.getBytes());
  });
});
