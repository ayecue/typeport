import { type JsonReader } from '../../src/index.js';
import { Level, Task } from '../fill.generated.js';
import { Ruler } from '../ruler.generated.js';
import { readValidatedValue, writeText } from './values.js';

export function convert<T>(value: Parameters<typeof writeText>[0], read: (reader: JsonReader) => T): T {
  return readValidatedValue(read, writeText(value));
}

export const ruler = new Ruler({ length: 3, marks: 7 });
export const task = new Task({ client: 'client', level: Level.High, owner: 'owner', priority: 1, retries: 2 });
