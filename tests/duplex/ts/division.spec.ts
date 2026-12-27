import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';

import { describe, expect, it } from 'vitest';

import {
  Calculation,
  Divide,
  Quotient
} from '../../../libs/duplex/ts/duplex-channel/test/calculator.client.generated.js';
import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';

describe('division protocol', () => {
  it('should encode the division request and decode the remainder', () => {
    expect(Calculation.versions[1].fingerprint).toBe(2_475_695_100);
    expect(Divide.id).toBe(2);

    const writer = new BinaryWriter();

    new Divide({ dividend: 301n, divisor: 3n, precision: 12 }).write(writer);
    expect(writer.getBytes()).toEqual(Uint8Array.of(0xda, 4, 6, 1, 12));

    const folder = process.env.TYPEPORT_EXCHANGE;

    if (folder) writeFileSync(join(folder, 'typescript/divide.bin'), writer.getBytes());

    const bytes = folder ? readFileSync(join(folder, 'quotient.bin')) : Uint8Array.of(1, 0xc8, 1, 2);
    const reader = new BinaryReader(bytes);
    const result = Divide.readResponseEnd(reader);

    reader.verifyEnd();
    expect(result).toStrictEqual(new Quotient.WithRemainder({ value: 100n, remainder: 1n }));
  });

  it('should reject undeclared precision flags', () => {
    const reader = new BinaryReader(Uint8Array.of(0xda, 4, 6, 2));

    expect(() => Divide.read(reader)).toThrow('invalid flags');
  });
});
