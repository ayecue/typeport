import { expect, it } from 'vitest';
import { Notice, Status, Tracking, Position } from '../../duplex-channel/test/tracking.provider.generated.js';
import { ProviderBatchPolicy } from '../src/index.js';

it('should_preserve_provider_bundles_without_applying_client_type_limits', () => {
  const policy = new ProviderBatchPolicy(Tracking, { bundle: { key: 5 } });

  // @ts-expect-error Only the client can send Position.
  expect(() => policy.describe(Position, undefined, false)).toThrow();
  expect(policy.describe(Status, undefined, false)).toEqual({
    messageId: Status.id,
    prompt: false,
    bodyLimit: Infinity,
    bundle: { key: 5 }
  });
  expect(policy.describe(Notice, 'common', true)).toMatchObject({ prompt: true, bundle: 'common' });
});

it('should_delegate_older_majors_to_the_negotiated_codec', () => {
  const policy = new ProviderBatchPolicy(Tracking, { bundle: 'common' });
  const current = { ...Tracking.version, native: true };

  expect(policy.selectPending(Status, current)).toBe('copy');
  expect(policy.selectPending(Notice, { ...current, minor: 0 })).toBe('encode');
  expect(policy.selectPending(Status, { ...current, minor: 0 })).toBe('unavailable');
  expect(policy.selectPending(Status, { major: 0, minor: 0, native: false })).toBe('encode');
});
