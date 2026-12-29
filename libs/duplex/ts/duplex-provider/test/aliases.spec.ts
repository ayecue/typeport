import { describe, expect, it } from 'vitest';
import { Capabilities, Message } from '@typeport/duplex-core';
import { BinaryReader, BinaryWriter, EncodeError, EncodeFailure } from '@typeport/typecast-binary';

import * as schema from '@typeport/duplex-test-support/fixtures/aliases.provider';

describe('provider schema aliases', () => {
  it('should preserve schema exports and use runtime bindings in the generated protocol', () => {
    expect([schema.BODY, schema.DUPLEX_CORE_1_0, schema.PATTERN_0]).toEqual([17, 18, 19]);
    expect(schema.Capabilities.requiredCapabilities).toBe(Capabilities.PERSISTENT);
    expect(schema.Message.fields.map((field) => field.name)).toEqual(['entry', 'counts']);

    const entry = new schema.Tag({ text: 'abc' });
    const message = new schema.Message({ entry, counts: { abc: 2 } });
    const writer = new BinaryWriter();

    writer.validate(true);
    expect(message).toBeInstanceOf(Message);
    entry.write(writer);
    message.write(writer);
    schema.Message.writeResponseEnd(writer, schema.ValueResponse.Added);
    schema.StreamExchange.writeMessageItem(writer, 7);
    schema.StreamExchange.writeResponseItem(writer, 8);

    const reader = new BinaryReader(writer.getBytes());

    reader.validates = true;
    expect(schema.Capabilities.handshake.readOpen(reader).text).toBe('abc');

    const decoded = schema.Message.read(reader);

    expect(decoded.entry.text).toBe('abc');
    expect(decoded.counts).toEqual({ abc: 2 });
    expect(schema.Message.readResponseEnd(reader)).toBe(schema.ValueResponse.Added);
    expect(schema.StreamExchange.readMessageItem(reader)).toBe(7);
    expect(schema.StreamExchange.readResponseItem(reader)).toBe(8);
  });

  it('should enforce patterns and version guards with colliding runtime names', () => {
    const writer = new BinaryWriter();

    writer.minor = 0;
    writer.validate(true);
    expect(() => schema.Message.writeResponseEnd(writer, schema.ValueResponse.Added)).toThrow(
      new EncodeError(EncodeFailure.Unavailable)
    );
    expect(() => new schema.Tag({ text: '123' }).write(writer)).toThrow();
  });
});
