import { describe, expect, it } from 'vitest';

import { Cursor, RequestHeaders, TransportId } from '../src/index.js';

describe('RequestHeaders', () => {
  it.each([
    ['0', 0n, true],
    [' +12 ', 12n, true],
    ['9007199254740993', 9007199254740993n, true],
    ['18446744073709551615', 18446744073709551615n, true],
    ['18446744073709551616', 0n, false],
    ['-1', 0n, false],
    ['1, 1', 0n, false],
    ['', 0n, false],
    [undefined, 0n, false]
  ])('should parse %j as the last acknowledged batch', (text, lastBatch, hasAcknowledgement) => {
    expect(new RequestHeaders(undefined, text)).toMatchObject({ lastBatch, hasAcknowledgement, hasTransport: false });
  });

  it('should distinguish missing and invalid transport ids', () => {
    const id = '0123456789abcdef0123456789abcdef';

    expect(new RequestHeaders(id.toUpperCase(), undefined)).toMatchObject({ hasTransport: true, transportId: id });
    expect(new RequestHeaders('0123', undefined)).toMatchObject({ hasTransport: true, transportId: undefined });
    expect(new RequestHeaders(undefined, undefined).hasTransport).toBe(false);
  });

  it('should generate transport ids with 32 hex digits', () => {
    const id = TransportId.createRandom();

    expect(TransportId.parse(id)).toBe(id);
    expect(TransportId.createRandom()).not.toBe(id);
  });
});

describe('Cursor', () => {
  it('should advance only to the next sequence', () => {
    const cursor = new Cursor();

    expect([2n, 1n, 1n, 3n, 2n].map((sequence) => cursor.advance(sequence))).toEqual([false, true, false, false, true]);
    expect(cursor.sequence).toBe(2n);
  });

  it('should reject zero negative and skipped sequences until the missing one arrives', () => {
    const cursor = new Cursor();

    expect(cursor.sequence).toBe(0n);
    expect(cursor.advance(0n)).toBe(false);
    expect(cursor.advance(-1n)).toBe(false);
    expect(cursor.advance(100n)).toBe(false);
    expect(cursor.sequence).toBe(0n);

    expect(cursor.advance(1n)).toBe(true);
    expect(cursor.advance(3n)).toBe(false);
    expect(cursor.sequence).toBe(1n);
    expect(cursor.advance(2n)).toBe(true);
    expect(cursor.advance(3n)).toBe(true);
    expect(cursor.sequence).toBe(3n);
  });
});

describe('TransportId and RequestHeaders edge cases', () => {
  it('should reject wrong lengths non hex and untrimmed transport ids', () => {
    const id = '0123456789abcdef0123456789abcdef';

    expect(TransportId.parse(id)).toBe(id);
    expect(TransportId.parse('0'.repeat(32))).toBe('0'.repeat(32));
    expect(TransportId.parse(id.slice(0, 31))).toBeUndefined();
    expect(TransportId.parse(`${id}0`)).toBeUndefined();
    expect(TransportId.parse(`${id.slice(0, 31)}g`)).toBeUndefined();
    expect(TransportId.parse(` ${id}`)).toBeUndefined();
    expect(TransportId.parse(`${id}\n`)).toBeUndefined();
    expect(TransportId.parse('01234567-89ab-cdef-0123-456789abcdef')).toBeUndefined();
    expect(TransportId.parse('')).toBeUndefined();
  });

  it('should track transport presence and acknowledgement independently', () => {
    const validId = 'ABCDEF0123456789ABCDEF0123456789';

    expect(new RequestHeaders(validId, '0')).toMatchObject({
      hasTransport: true,
      transportId: validId.toLowerCase(),
      hasAcknowledgement: true,
      lastBatch: 0n
    });
    expect(new RequestHeaders(validId, 'invalid')).toMatchObject({
      hasTransport: true,
      transportId: validId.toLowerCase(),
      hasAcknowledgement: false,
      lastBatch: 0n
    });
    expect(new RequestHeaders('invalid-id, other-id', '7')).toMatchObject({
      hasTransport: true,
      transportId: undefined,
      hasAcknowledgement: true,
      lastBatch: 7n
    });
    expect(new RequestHeaders(undefined, '0')).toMatchObject({
      hasTransport: false,
      transportId: undefined,
      hasAcknowledgement: true,
      lastBatch: 0n
    });

    for (const invalidAck of ['0x10', '1e2', '1.0', '+', '-0']) {
      expect(new RequestHeaders(undefined, invalidAck)).toMatchObject({
        hasAcknowledgement: false,
        lastBatch: 0n
      });
    }
  });
});
