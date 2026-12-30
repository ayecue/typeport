import { type JsonReader } from '../../src/index.js';
import { Level, Task } from '@typeport/typecast-test-support/json/fill';
import { Ruler } from '@typeport/typecast-test-support/json/ruler';
import { readValidatedValue, writeText } from '@typeport/typecast-test-support';

export function convert<T>(value: Parameters<typeof writeText>[0], read: (reader: JsonReader) => T): T {
  return readValidatedValue(read, writeText(value));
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
