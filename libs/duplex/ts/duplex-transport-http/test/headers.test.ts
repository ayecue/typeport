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
  ])('should_parse_%j_as_the_last_acknowledged_batch', (text, lastBatch, hasAcknowledgement) => {
    expect(new RequestHeaders(undefined, text)).toMatchObject({ lastBatch, hasAcknowledgement, hasTransport: false });
  });

  it('should_distinguish_missing_and_invalid_transport_ids', () => {
    const id = '0123456789abcdef0123456789abcdef';

    expect(new RequestHeaders(id.toUpperCase(), undefined)).toMatchObject({ hasTransport: true, transportId: id });
    expect(new RequestHeaders('0123', undefined)).toMatchObject({ hasTransport: true, transportId: undefined });
    expect(new RequestHeaders(undefined, undefined).hasTransport).toBe(false);
  });

  it('should_generate_transport_ids_with_32_hex_digits', () => {
    const id = TransportId.createRandom();

    expect(TransportId.parse(id)).toBe(id);
    expect(TransportId.createRandom()).not.toBe(id);
  });
});

describe('Cursor', () => {
  it('should_advance_only_to_the_next_sequence', () => {
    const cursor = new Cursor();

    expect([2n, 1n, 1n, 3n, 2n].map((sequence) => cursor.advance(sequence))).toEqual([false, true, false, false, true]);
    expect(cursor.sequence).toBe(2n);
  });
});
