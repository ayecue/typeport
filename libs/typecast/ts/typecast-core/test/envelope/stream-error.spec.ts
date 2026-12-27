import { describe, expect, it } from 'vitest';

import { StreamError } from '../../src/index.js';

describe('StreamError', () => {
  it('should be a range error naming the limit a record broke', () => {
    const error = StreamError.createRecordSize(300, 200);

    expect(error).toBeInstanceOf(RangeError);
    expect(error.message).toBe('a record of 300 bytes is longer than 200');
  });

  it('includes the error name in string and stack output', () => {
    const error = StreamError.createRecordSize(5, 1);

    expect(error).toBeInstanceOf(StreamError);
    expect(error).toBeInstanceOf(Error);
    expect(error.name).toBe('StreamError');
    expect(String(error)).toBe('StreamError: a record of 5 bytes is longer than 1');
    expect(error.stack?.split('\n')[0]).toBe('StreamError: a record of 5 bytes is longer than 1');
  });

  it('should format zero and maximum safe record boundaries', () => {
    expect(StreamError.createRecordSize(0, 0).message).toBe('a record of 0 bytes is longer than 0');
    expect(StreamError.createRecordSize(Number.MAX_SAFE_INTEGER, Number.MAX_SAFE_INTEGER - 1).message).toBe(
      `a record of ${Number.MAX_SAFE_INTEGER} bytes is longer than ${Number.MAX_SAFE_INTEGER - 1}`
    );
  });

  it('should describe header size violations as stream errors', () => {
    const error = StreamError.createHeaderSize(4);

    expect(error).toBeInstanceOf(StreamError);
    expect(error).toBeInstanceOf(RangeError);
    expect(error.name).toBe('StreamError');
    expect(error.message).toBe('a record header exceeds 4 bytes');
    expect(String(error)).toBe('StreamError: a record header exceeds 4 bytes');
  });

  it('should describe incomplete record input as a stream error', () => {
    const error = StreamError.createIncomplete();

    expect(error).toBeInstanceOf(StreamError);
    expect(error).toBeInstanceOf(RangeError);
    expect(error.name).toBe('StreamError');
    expect(error.message).toBe('the input ends inside a record');
  });

  it('should allocate a new error instance for every factory call', () => {
    const first = StreamError.createIncomplete();
    const second = StreamError.createIncomplete();

    expect(first).not.toBe(second);
    expect(first.message).toBe(second.message);
    expect(first.stack).not.toBeUndefined();
  });
});
