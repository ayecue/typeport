import { PendingEncoding, Bundle } from '@typeport/duplex-strategy';
import { describe, expect, it } from 'vitest';

import { Notice, Position, Status, Tracking } from '../../duplex-channel/test/tracking.provider.generated.js';
import { ProviderBatchPolicy } from '../src/index.js';

describe('ProviderBatchPolicy boundaries', () => {
  it.each([
    ['native current session', { major: 1, minor: 1, native: true }, PendingEncoding.Copy],
    ['native newer minor session', { major: 1, minor: 4, native: true }, PendingEncoding.Copy],
    ['native older minor session', { major: 1, minor: 0, native: true }, PendingEncoding.Encode],
    ['native older major session', { major: 0, minor: 5, native: true }, PendingEncoding.Unavailable],
    ['non-native older major session', { major: 0, minor: 0, native: false }, PendingEncoding.Encode],
    ['non-native current major session', { major: 1, minor: 0, native: false }, PendingEncoding.Unavailable],
    ['non-native newer major session', { major: 2, minor: 0, native: false }, PendingEncoding.Unavailable]
  ] as const)('should resolve notice pending encoding for %s', (_label, session, expectedEncoding) => {
    const policy = new ProviderBatchPolicy(Tracking, { bundle: Bundle.COMMON });

    expect(policy.selectPendingEncoding(Notice, session)).toBe(expectedEncoding);
  });

  it('should defer since checks to the codec for non native older major sessions', () => {
    const policy = new ProviderBatchPolicy(Tracking, { bundle: Bundle.COMMON });

    expect(Notice.since).toBe(0);
    expect(Status.since).toBe(1);
    expect(policy.selectPendingEncoding(Status, { major: 0, minor: 0, native: false })).toBe(PendingEncoding.Encode);
    expect(policy.selectPendingEncoding(Status, { major: 1, minor: 0, native: true })).toBe(
      PendingEncoding.Unavailable
    );
    expect(policy.selectPendingEncoding(Status, { major: 1, minor: 1, native: true })).toBe(PendingEncoding.Copy);
  });

  it('should mark undeclared or subclassed messages unavailable', () => {
    class SubNotice extends Notice {}

    const policy = new ProviderBatchPolicy(Tracking, { bundle: Bundle.COMMON });
    const session = { major: 0, minor: 0, native: false };

    expect(policy.selectPendingEncoding(SubNotice, session)).toBe(PendingEncoding.Unavailable);
    // @ts-expect-error Only the client can send Position.
    expect(policy.selectPendingEncoding(Position, session)).toBe(PendingEncoding.Unavailable);
  });

  it('should snapshot protocol version at policy construction', () => {
    const version = { major: 1, minor: 1 };
    const policy = new ProviderBatchPolicy({ ...Tracking, version }, { bundle: Bundle.COMMON });

    version.major = 0;
    version.minor = 0;

    expect(policy.selectPendingEncoding(Notice, { major: 1, minor: 1, native: true })).toBe(PendingEncoding.Copy);
    expect(policy.selectPendingEncoding(Notice, { major: 0, minor: 0, native: false })).toBe(PendingEncoding.Encode);
    expect(policy.selectPendingEncoding(Notice, { major: 1, minor: 0, native: true })).toBe(PendingEncoding.Encode);
  });

  it('should return independent bundles and always report infinite body limit', () => {
    const optionsBundle = { key: 6 };
    const policy = new ProviderBatchPolicy(Tracking, { bundle: optionsBundle });
    const first = policy.describe(Status, undefined, false);
    const second = policy.describe(Status, undefined, true);

    expect(first).toEqual({
      messageId: Status.id,
      prompt: false,
      bundle: { key: 6 },
      bodyLimit: Infinity
    });
    expect(second.prompt).toBe(true);
    expect(first.bundle).not.toBe(second.bundle);
    expect(first.bundle).not.toBe(optionsBundle);

    optionsBundle.key = 100;
    expect(policy.describe(Status, undefined, false).bundle).toEqual({ key: 6 });
    expect(policy.describe(Status, Bundle.COMMON, true)).toMatchObject({ bundle: Bundle.COMMON, prompt: true });
    expect(policy.describe(Status, { key: 2 }, false).bundle).toEqual({ key: 2 });
  });

  it('should reject client messages in describe with the declared error', () => {
    const policy = new ProviderBatchPolicy(Tracking, { bundle: Bundle.COMMON });

    // @ts-expect-error Only the client can send Position.
    expect(() => policy.describe(Position, undefined, false)).toThrowError(
      new TypeError('Expected an outgoing message from the provider catalog')
    );
  });
});
