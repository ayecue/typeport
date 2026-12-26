import { expect, it } from 'vitest';
import { Event, Notice, Position, Tracking } from '../../duplex-channel/test/tracking.client.generated.js';
import { ClientBatchPolicy } from '../src/index.js';

it.each([true, false])('should_resolve_client_limits_and_copy_bundles_%s', (validates) => {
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

it('should_recheck_the_negotiated_minor_before_admitting_queued_messages', () => {
  const policy = new ClientBatchPolicy(Tracking, { bundle: 'common', validates: true });
  const current = { ...Tracking.version, native: true };
  const earlier = { ...current, minor: 0 };

  expect(policy.selectPending(Event, current)).toBe('copy');
  expect(policy.selectPending(Event, earlier)).toBe('encode');
  expect(policy.selectPending(Position, earlier)).toBe('unavailable');
  expect(policy.selectPending(Position, { ...current, native: false })).toBe('unavailable');
});
