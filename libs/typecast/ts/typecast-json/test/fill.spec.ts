import { describe, expect, it } from 'vitest';

import { JsonReader } from '../src/index.js';
import { Level, Task } from '@typeport/typecast-test-support/json/fill';

describe('minor fills', () => {
  it('should fill mandatory fields absent from JSON', () => {
    const result = Task.readJson(JsonReader.parse('{"client":"root","level":"High"}'));

    expect(result.client).toBe('root');
    expect(result.level).toBe(Level.High);
    expect(result.owner).toBe('root');
    expect(result.priority).toBe(2);
    expect(result.retries).toBe(3);
  });
});
