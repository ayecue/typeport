import { PendingEncoding, Bundle } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { Event, Notice, Position, Tracking } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { ClientBatchPolicy } from '../src/index.js';

describe('client batch policy', () => {
  it.each([true, false])('should resolve client limits and copy bundles %s', (validates) => {
    const bundle = { key: 3 };
    const policy = new ClientBatchPolicy(Tracking, { bundle, validates });
    const selected = { key: 7 };
    const prompt = policy.describe(Position, selected, true);

    // @ts-expect-error Only the provider can send Notice.
    expect(() => policy.describe(Notice, undefined, true)).toThrow();
    bundle.key++;
    selected.key++;
    expect(prompt).toEqual({
      messageId: Position.id,
      prompt: true,
      bundle: { key: 7 },
      bodyLimit: validates ? Position.limit : Infinity
    });
    expect(policy.describe(Event, undefined, false)).toMatchObject({ bundle: { key: 3 }, prompt: false });
  });

  it('should recheck the negotiated minor before admitting queued messages', () => {
    const policy = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: true });
    const current = { ...Tracking.version, native: true };
    const earlier = { ...current, minor: 0 };

    expect(policy.selectPendingEncoding(Event, current)).toBe(PendingEncoding.Copy);
    expect(policy.selectPendingEncoding(Event, earlier)).toBe(PendingEncoding.Encode);
    expect(policy.selectPendingEncoding(Position, earlier)).toBe(PendingEncoding.Unavailable);
    expect(policy.selectPendingEncoding(Position, { ...current, native: false })).toBe(PendingEncoding.Unavailable);
  });
});
