import { PendingEncoding, Bundle } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';
import { Notice, Status, Tracking, Position } from '../../duplex-channel/test/tracking.provider.generated.js';
import { ProviderBatchPolicy } from '../src/index.js';

describe('provider batch policy', () => {
  it('should preserve provider bundles without applying client type limits', () => {
    const policy = new ProviderBatchPolicy(Tracking, { bundle: { key: 5 } });

    // @ts-expect-error Only the client can send Position.
    expect(() => policy.describe(Position, undefined, false)).toThrow();
    expect(policy.describe(Status, undefined, false)).toEqual({
      messageId: Status.id,
      prompt: false,
      bodyLimit: Infinity,
      bundle: { key: 5 }
    });
    expect(policy.describe(Notice, Bundle.COMMON, true)).toMatchObject({ prompt: true, bundle: Bundle.COMMON });
  });

  it('should delegate older majors to the negotiated codec', () => {
    const policy = new ProviderBatchPolicy(Tracking, { bundle: Bundle.COMMON });
    const current = { ...Tracking.version, native: true };

    expect(policy.selectPendingEncoding(Status, current)).toBe(PendingEncoding.Copy);
    expect(policy.selectPendingEncoding(Notice, { ...current, minor: 0 })).toBe(PendingEncoding.Encode);
    expect(policy.selectPendingEncoding(Status, { ...current, minor: 0 })).toBe(PendingEncoding.Unavailable);
    expect(policy.selectPendingEncoding(Status, { major: 0, minor: 0, native: false })).toBe(PendingEncoding.Encode);
  });
});
