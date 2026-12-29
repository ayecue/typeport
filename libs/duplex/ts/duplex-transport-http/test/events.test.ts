import { describe, expect, it, vi } from 'vitest';

import { CodecError, EventReader, Events } from '../src/index.js';
import { readEvents as read } from './support/codec.js';

describe('Events', () => {
  it('should format events with sequence and standard base64', () => {
    expect(Events.format(12n, Uint8Array.of(0xfb, 0xff))).toBe('id: 12\ndata: +/8=\n\n');
    expect(new TextDecoder().decode(Events.PREAMBLE)).toBe(': open\n\n');
    expect(new TextDecoder().decode(Events.HEARTBEAT)).toBe(': alive\n\n');
  });

  it('should parse events across byte boundaries comments and carriage returns', () => {
    const batch = Uint8Array.from({ length: 700 }, (_, index) => index);
    const text = `: open\n\n${Events.format(2n ** 53n + 1n, batch)}: alive\r\n\r\nid:7\r\ndata:CQ==\r\n\r\n`;
    const events: [bigint, Uint8Array][] = [];
    const reader = new EventReader(700);

    for (const byte of new TextEncoder().encode(text))
      reader.process(Uint8Array.of(byte), (...event) => events.push(event));
    reader.finish();
    expect(events).toEqual([
      [2n ** 53n + 1n, batch],
      [7n, Uint8Array.of(9)]
    ]);
  });

  it.each([
    ['without data', 'id: 1\n\n'],
    ['without an ID', 'data: CQ==\n\n'],
    ['with a zero ID', 'id: 0\ndata: CQ==\n\n'],
    ['with two IDs', 'id: 1\nid: 2\ndata: CQ==\n\n'],
    ['with an ID above 64 bits', 'id: 18446744073709551616\ndata: CQ==\n\n'],
    ['without padding', 'id: 1\ndata: CQ\n\n'],
    ['with characters outside the alphabet', 'id: 1\ndata: C-==\n\n'],
    ['with an unknown field', 'event: x\n\n'],
    ['that is incomplete', 'id: 1\ndata: CQ==\n']
  ])('should reject invalid event %s', (_, text) => {
    expect(() => read(text)).toThrow(CodecError);
  });

  it('should limit batch size and unterminated lines', () => {
    expect(read(Events.format(1n, new Uint8Array(4)), 4)).toHaveLength(1);
    expect(() => read(Events.format(1n, new Uint8Array(5)), 4)).toThrow(CodecError);
    expect(() => read(`: ${'x'.repeat(100)}`, 4)).toThrow(CodecError);
  });

  it('should preserve unread event input on pause', () => {
    const reader = new EventReader(64);
    const receive = vi.fn();
    const text = Events.format(1n, Uint8Array.of(1)) + Events.format(2n, Uint8Array.of(2));

    reader.process(new TextEncoder().encode(text), receive, () => true);
    expect(receive).toHaveBeenCalledTimes(1);
    reader.resume(receive);
    expect(receive).toHaveBeenLastCalledWith(2n, Uint8Array.of(2));
    reader.finish();
  });
});
