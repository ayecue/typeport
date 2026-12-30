import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter } from '../src/index.js';
import { Level, Task } from '@typeport/typecast-test-support/binary/fill';

describe('minor fills', () => {
  it('should fill fields an older minor did not write', () => {
    const writer = new BinaryWriter();
    const value = new Task({
      client: 'root',
      level: Level.High,
      isUrgent: true,
      owner: 'ignored',
      priority: 9,
      retries: 9,
      effort: 9
    });

    writer.minor = 0;
    value.write(writer);

    const reader = new BinaryReader(writer.getBytes());

    reader.minor = 0;

    const result = Task.read(reader);

    expect(result.owner).toBe('root');
    expect(result.priority).toBe(2);
    expect(result.retries).toBe(3);
    reader.verifyEnd();
  });

  it('should map both bool values', () => {
    const readEffort = (isUrgent: boolean) => {
      const writer = new BinaryWriter();

      writer.minor = 0;
      new Task({
        client: 'root',
        level: Level.Low,
        isUrgent,
        owner: 'ignored',
        priority: 9,
        retries: 9,
        effort: 9
      }).write(writer);

      const reader = new BinaryReader(writer.getBytes());

      reader.minor = 0;

      return Task.read(reader).effort;
    };

    expect(readEffort(true)).toBe(8);
    expect(readEffort(false)).toBe(5);
  });
});
