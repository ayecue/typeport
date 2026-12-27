import { PendingEncoding, Bundle } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';

import { Event, Notice, Position, Tracking } from '../../duplex-channel/test/tracking.client.generated.js';
import { ClientBatchPolicy } from '../src/index.js';

describe('ClientBatchPolicy boundaries', () => {
  it.each([
    ['native current session', { major: 1, minor: 1, native: true }, PendingEncoding.Copy],
    ['native newer minor session', { major: 1, minor: 3, native: true }, PendingEncoding.Copy],
    ['native older minor session', { major: 1, minor: 0, native: true }, PendingEncoding.Encode],
    ['native older major session', { major: 0, minor: 5, native: true }, PendingEncoding.Unavailable],
    ['native newer major session', { major: 2, minor: 0, native: true }, PendingEncoding.Unavailable],
    ['migrated older major session', { major: 0, minor: 0, native: false }, PendingEncoding.Unavailable],
    ['non-native current major session', { major: 1, minor: 0, native: false }, PendingEncoding.Unavailable]
  ] as const)('should resolve event pending encoding for %s', (_label, session, expectedEncoding) => {
    const policy = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: true });

    expect(policy.selectPendingEncoding(Event, session)).toBe(expectedEncoding);
  });

  it('should require the session minor to cover the message introduction minor', () => {
    const policy = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: true });

    expect(policy.selectPendingEncoding(Position, { major: 1, minor: 1, native: true })).toBe(PendingEncoding.Copy);
    expect(policy.selectPendingEncoding(Position, { major: 1, minor: 0, native: true })).toBe(
      PendingEncoding.Unavailable
    );
  });

  it('should mark undeclared or subclassed messages unavailable', () => {
    class SubEvent extends Event {}

    const policy = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: true });
    const session = { major: 1, minor: 5, native: true };

    expect(policy.selectPendingEncoding(SubEvent, session)).toBe(PendingEncoding.Unavailable);
    // @ts-expect-error Only the provider can send Notice.
    expect(policy.selectPendingEncoding(Notice, session)).toBe(PendingEncoding.Unavailable);
  });

  it('should snapshot protocol version at policy construction', () => {
    const version = { major: 1, minor: 1 };
    const policy = new ClientBatchPolicy({ ...Tracking, version }, { bundle: Bundle.COMMON, validates: true });

    version.minor = 0;

    expect(policy.selectPendingEncoding(Event, { major: 1, minor: 1, native: true })).toBe(PendingEncoding.Copy);
    expect(policy.selectPendingEncoding(Event, { major: 1, minor: 0, native: true })).toBe(PendingEncoding.Encode);
  });

  it('should return independent bundle descriptions that do not alias options or each other', () => {
    const optionsBundle = { key: 9 };
    const policy = new ClientBatchPolicy(Tracking, { bundle: optionsBundle, validates: false });
    const first = policy.describe(Event, undefined, false);
    const second = policy.describe(Event, undefined, true);

    expect(first).toEqual({
      messageId: Event.id,
      prompt: false,
      bundle: { key: 9 },
      bodyLimit: Infinity
    });
    expect(second).toEqual({
      messageId: Event.id,
      prompt: true,
      bundle: { key: 9 },
      bodyLimit: Infinity
    });
    expect(first.bundle).not.toBe(second.bundle);
    expect(first.bundle).not.toBe(optionsBundle);

    if (first.bundle !== Bundle.COMMON) Reflect.set(first.bundle, 'key', 777);

    expect(policy.describe(Event, undefined, false).bundle).toEqual({ key: 9 });
    expect(policy.describe(Event, { key: 4 }, false).bundle).toEqual({ key: 4 });
    expect(policy.describe(Event, Bundle.COMMON, false).bundle).toBe(Bundle.COMMON);
  });

  it('should report the declared body limit only when validating', () => {
    const strict = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: true });
    const lax = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: false });

    expect(strict.describe(Position, undefined, true)).toEqual({
      messageId: Position.id,
      prompt: true,
      bundle: Bundle.COMMON,
      bodyLimit: Position.limit
    });
    expect(lax.describe(Position, undefined, false).bodyLimit).toBe(Infinity);
  });

  it('should reject foreign messages in describe with the declared error', () => {
    class SubEvent extends Event {}

    const policy = new ClientBatchPolicy(Tracking, { bundle: Bundle.COMMON, validates: true });

    expect(() => policy.describe(SubEvent, undefined, false)).toThrowError(
      new TypeError('Expected an outgoing message from the client catalog')
    );
    // @ts-expect-error Only the provider can send Notice.
    expect(() => policy.describe(Notice, undefined, false)).toThrowError(
      new TypeError('Expected an outgoing message from the client catalog')
    );
  });
});
