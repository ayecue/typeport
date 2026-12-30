import { BinaryReader, BinaryWriter } from '../../src/index.js';
import { Level, Task } from '@typeport/typecast-test-support/binary/fill';
import { Ruler } from '@typeport/typecast-test-support/binary/ruler';

export function convert<T>(value: { write(writer: BinaryWriter): void }, read: (reader: BinaryReader) => T): T {
  const writer = new BinaryWriter();

  writer.validate(true);
  value.write(writer);

  const reader = new BinaryReader(writer.getBytes());

  reader.validates = true;

  const result = read(reader);

  reader.verifyEnd();

  return result;
}

export const ruler = new Ruler({ length: 3, marks: 7 });
export const task = new Task({
  client: 'client',
  level: Level.High,
  isUrgent: true,
  owner: 'owner',
  priority: 1,
  retries: 2,
  effort: 3
});
