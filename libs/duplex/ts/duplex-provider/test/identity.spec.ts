import { NO_CONNECTION } from '@typeport/duplex-channel/endpoint';
import { describe, expect, it } from 'vitest';

import { ConnectionIdentity } from '../src/handshake/identity.js';

describe('ConnectionIdentity', () => {
  it('should replace a zero hash with the first connection ID avoiding no connection', () => {
    expect(NO_CONNECTION).toBe(0);
    expect(ConnectionIdentity.generateConnectionId(new Uint8Array(0))).toBe(1);
    expect(ConnectionIdentity.generateConnectionId(new Uint8Array(4))).toBe(1);
    expect(ConnectionIdentity.generateConnectionId(new Uint8Array(16))).toBe(1);
  });

  it('should be deterministic non mutating and ignore bytes outside a subarray view', () => {
    const backing = Uint8Array.of(0xff, 0xff, 1, 2, 3, 4, 5, 6, 7, 8, 0xff, 0xff);
    const view = backing.subarray(2, 10);
    const copy = Uint8Array.from(view);
    const backingSnapshot = Uint8Array.from(backing);

    const id = ConnectionIdentity.generateConnectionId(view);

    expect(id).toBe(ConnectionIdentity.generateConnectionId(copy));
    expect(id).toBe(ConnectionIdentity.generateConnectionId(view));
    expect(backing).toEqual(backingSnapshot);
    expect(id).toBeGreaterThanOrEqual(1);
    expect(id).toBeLessThanOrEqual(0xffff_ffff);
  });

  it('should produce unsigned non zero 32 bit ids for varied word aligned inputs', () => {
    const inputs = [
      Uint8Array.of(1, 0, 0, 0),
      Uint8Array.of(0, 0, 0, 1),
      new Uint8Array(32).fill(0xff),
      Uint8Array.from({ length: 32 }, (_, index) => index * 7)
    ];

    const ids = inputs.map((input) => ConnectionIdentity.generateConnectionId(input));

    for (const id of ids) {
      expect(Number.isInteger(id)).toBe(true);
      expect(id).not.toBe(NO_CONNECTION);
      expect(id).toBeGreaterThanOrEqual(1);
      expect(id).toBeLessThanOrEqual(0xffff_ffff);
    }

    expect(new Set(ids).size).toBe(ids.length);
  });

  it('should throw a range error when input length is not a multiple of word bytes', () => {
    expect(() => ConnectionIdentity.generateConnectionId(Uint8Array.of(1, 2, 3))).toThrowError(RangeError);
    expect(() => ConnectionIdentity.generateConnectionId(Uint8Array.of(1, 2, 3, 4, 5))).toThrowError(RangeError);
  });
});
