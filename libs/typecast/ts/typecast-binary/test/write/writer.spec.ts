import { describe, expect, it } from 'vitest';

import { Requirement, ValidationError } from '@typeport/typedef-core';

import { BinaryReader, BinaryWriter, LengthEnvelope } from '../../src/index.js';

describe('BinaryWriter', () => {
  it('should write what the reader reads', () => {
    const writer = new BinaryWriter();

    writer.writeVaruint(16_384);
    writer.writeString('test');

    const reader = new BinaryReader(writer.getBytes());

    expect([reader.readVaruint(), reader.readString()]).toEqual([16_384, 'test']);
    reader.verifyEnd();
  });

  it('should report the requirement a string read violates', () => {
    const writer = new BinaryWriter();

    writer.writeString('long');

    const reader = new BinaryReader(writer.getBytes());

    reader.validates = true;

    const read = (): string => reader.readValidatedString(0, 2);

    expect(read).toThrow(new ValidationError(Requirement.MaxLength));
  });

  it('should grow a writer created without room', () => {
    const writer = new BinaryWriter(0);

    writer.writeByte(7);

    expect([...writer.getBytes()]).toEqual([7]);
  });

  it('should refuse varuints its reader refuses and lengths a header cannot frame', () => {
    expect(() => new BinaryWriter().writeVaruint(2 ** 32)).toThrow(RangeError);
    expect(() => new BinaryWriter().writeVaruint64(-1n)).toThrow(RangeError);
    expect(() => LengthEnvelope.instance.createHeader(2 ** 28)).toThrow(RangeError);
  });
});
