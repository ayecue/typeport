import { describe, expect, it } from 'vitest';
import { ValidationError } from '@typeport/typedef-core';
import { BinaryReader, BinaryWriter } from '../src/index.js';
import { TextSample } from '@typeport/typecast-test-support/binary/strings';
import { encode } from '@typeport/typecast-test-support';

describe('binary string encodings', () => {
  it('selects each encoding independently', () => {
    const sample = new TextSample({
      title: 'é',
      body: '\ufeff🙂',
      labels: { 東: ['é'] },
      lines: [null, 'A'],
      suffix: 'Z'
    });
    const bytes = Uint8Array.of(
      2,
      0xc3,
      0xa9,
      6,
      0xff,
      0xfe,
      0x3d,
      0xd8,
      0x42,
      0xde,
      1,
      2,
      0x71,
      0x67,
      1,
      2,
      0xc3,
      0xa9,
      2,
      0,
      1,
      2,
      65,
      0,
      1,
      90
    );
    const reader = new BinaryReader(bytes);

    reader.validates = true;
    expect(encode(sample)).toEqual(bytes);
    expect(TextSample.read(reader)).toEqual(sample);
    reader.verifyEnd();
  });

  it('checks UTF-8 byte lengths and patterns after transcoding', () => {
    const read = (body: string) => {
      const sample = new TextSample({ title: '', body, labels: {}, lines: [], suffix: '' });
      const reader = new BinaryReader(encode(sample));

      reader.validates = true;

      return TextSample.read(reader);
    };

    expect(read('12345678').body).toBe('12345678');
    expect(() => read('東東東')).toThrow(ValidationError);
    expect(() => read('\n')).toThrow(ValidationError);
  });

  it('counts UTF-8 bytes when only the length is constrained', () => {
    const writer = new BinaryWriter();

    writer.validates = true;
    writer.writeValidatedUtf16Le('東', 3, 3);

    const reader = new BinaryReader(writer.getBytes());

    reader.validates = true;
    expect(reader.readValidatedUtf16Le(3, 3)).toBe('東');
    expect(() => writer.writeValidatedUtf16Le('東', 0, 2)).toThrow(ValidationError);
  });

  it('rejects malformed or truncated UTF-16LE even without validation', () => {
    for (const bytes of [
      [1, 0],
      [2, 0],
      [2, 0, 0xd8],
      [2, 0, 0xdc],
      [4, 0, 0xd8, 65, 0]
    ])
      expect(() => new BinaryReader(Uint8Array.from(bytes)).readUtf16Le()).toThrow();
    expect(() => new BinaryWriter().writeUtf16Le('\ud800')).toThrow(TypeError);
  });
});
