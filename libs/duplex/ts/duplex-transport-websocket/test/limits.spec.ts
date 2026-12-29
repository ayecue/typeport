import { describe, expect, it } from 'vitest';

import { WebSocketLimits } from '../src/index.js';

describe('WebSocketLimits', () => {
  it('should apply default limits and freeze instances', () => {
    const limits = new WebSocketLimits();

    expect(limits.maxPayload).toBe(16 * 1024 * 1024);
    expect(limits.maxPendingBytes).toBe(16 * 1024 * 1024);
    expect(Object.isFrozen(limits)).toBe(true);
  });

  it('should accept boundary payload 1 and max signed 32 bit payload and custom partial options', () => {
    const minimum = new WebSocketLimits({ maxPayload: 1, maxPendingBytes: 1 });
    const maximum = new WebSocketLimits({ maxPayload: 0x7fff_ffff });
    const customPending = new WebSocketLimits({ maxPendingBytes: 2 ** 31 });

    expect(minimum.maxPayload).toBe(1);
    expect(minimum.maxPendingBytes).toBe(1);
    expect(maximum.maxPayload).toBe(0x7fff_ffff);
    expect(maximum.maxPendingBytes).toBe(16 * 1024 * 1024);

    expect(customPending.maxPendingBytes).toBe(2 ** 31);
    expect(customPending.maxPayload).toBe(16 * 1024 * 1024);
  });

  it.each([0, -1, 2 ** 31, 1.5, Number.NaN, Number.POSITIVE_INFINITY, 2 ** 53])(
    'should reject invalid max payload %s',
    (maxPayload) => {
      expect(() => new WebSocketLimits({ maxPayload })).toThrowError(new RangeError('Invalid WebSocket maxPayload'));
    }
  );

  it.each([0, -1, 0.5, Number.NaN, Number.POSITIVE_INFINITY, 2 ** 53])(
    'should reject invalid max pending bytes %s',
    (maxPendingBytes) => {
      expect(() => new WebSocketLimits({ maxPendingBytes })).toThrowError(
        new RangeError('Invalid WebSocket maxPendingBytes')
      );
    }
  );
});
