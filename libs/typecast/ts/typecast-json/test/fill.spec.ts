import { describe, expect, it } from 'vitest';

import { JsonReader } from '../src/index.js';
import { Level, Task } from '@typeport/typecast-test-support/json/fill';

describe('minor fills', () => {
  it('should fill mandatory fields absent from JSON', () => {
    const result = Task.readJson(JsonReader.parse('{"client":"root","level":"High","isUrgent":true}'));

    expect(result.client).toBe('root');
    expect(result.level).toBe(Level.High);
    expect(result.owner).toBe('root');
    expect(result.priority).toBe(2);
    expect(result.retries).toBe(3);
  });

  it('should map both bool values', () => {
    const readEffort = (isUrgent: boolean) =>
      Task.readJson(JsonReader.parse(`{"client":"root","level":"Low","isUrgent":${isUrgent}}`)).effort;

    expect(readEffort(true)).toBe(8);
    expect(readEffort(false)).toBe(5);
  });
});
