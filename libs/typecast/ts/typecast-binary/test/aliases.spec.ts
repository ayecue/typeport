import { expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '../src/index.js';
import { BODY, PATTERN_0, Tag, TYPECAST_BINARY_0_1 } from './aliases.generated.js';

it('should_decode_records_inside_a_variant_named_after_the_binary_reader', () => {
  const writer = new BinaryWriter();
  const value = new Tag.BinaryReader({ labels: { name: 'abc' } });

  writer.validate(true);
  value.write(writer);

  const decoded = Tag.read(new BinaryReader(writer.getBytes()));

  expect(decoded).toBeInstanceOf(Tag.BinaryReader);
  expect(decoded).toMatchObject({ labels: { name: 'abc' } });
  expect([TYPECAST_BINARY_0_1, PATTERN_0, BODY]).toEqual([5, 6, 7]);
});
