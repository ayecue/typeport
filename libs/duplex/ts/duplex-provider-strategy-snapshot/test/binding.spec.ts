import { DeliveryStatus } from '@typeport/duplex-strategy';
import { ProviderSession } from '@typeport/duplex-provider-strategy';
import type { ProviderSender } from '@typeport/duplex-provider-strategy';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { describe, expect, it, vi } from 'vitest';

import { Location, Status } from '../../duplex-channel/test/tracking.provider.generated.js';
import { ProviderSnapshotBinding, ProviderSnapshotBinder } from '../src/index.js';
import { createSessionWithProbe, snapshotOptions } from './support/binding.js';

describe('ProviderSnapshotBinding', () => {
  it('should require a provider session instance rather than a structural lookalike', () => {
    const { session } = createSessionWithProbe();
    const lookalike = {
      connection: session.connection,
      version: session.version,
      maxMessage: session.maxMessage,
      bind: vi.fn(),
      submit: vi.fn(),
      invalidate: vi.fn(),
      flush: vi.fn()
    } as unknown as ProviderSession<typeof Status>;

    expect(() => new ProviderSnapshotBinding(lookalike, Status, snapshotOptions)).toThrowError(
      new TypeError('Expected a provider sender')
    );
    expect(lookalike.bind).not.toHaveBeenCalled();
  });

  it('should bind its type with the snapshots strategy at construction', () => {
    const { probe, session } = createSessionWithProbe();
    const bind = vi.spyOn(probe, 'bind');

    new ProviderSnapshotBinding(session, Status, snapshotOptions);

    expect(bind).toHaveBeenCalledExactlyOnceWith(Status, SnapshotStrategy, snapshotOptions);
  });

  it('should propagate a rejected strategy binding from construction', () => {
    const { probe, session } = createSessionWithProbe();
    const failure = new RangeError('snapshot key limit');

    vi.spyOn(probe, 'bind').mockImplementation(() => {
      throw failure;
    });

    expect(() => new ProviderSnapshotBinding(session, Status, snapshotOptions)).toThrow(failure);
  });

  it('should forward submissions and return session statuses', () => {
    const { probe, session } = createSessionWithProbe();
    const submit = vi.spyOn(probe, 'submit');
    const binding = new ProviderSnapshotBinding(session, Status, snapshotOptions);
    const message = new Status({ entityId: 4, text: 'online' });

    expect(binding.submit(message)).toBe(DeliveryStatus.Stored);
    probe.nextSubmissionStatus = DeliveryStatus.Replaced;
    expect(binding.submit(message)).toBe(DeliveryStatus.Replaced);
    expect(submit).toHaveBeenNthCalledWith(1, message);
    expect(submit).toHaveBeenNthCalledWith(2, message);
  });

  it('should reject subclass foreign and plain submissions before reaching the sender', () => {
    class SubStatus extends Status {}

    const { probe, session } = createSessionWithProbe();
    const submit = vi.spyOn(probe, 'submit');
    const binding = new ProviderSnapshotBinding(session, Status, snapshotOptions);

    expect(() => binding.submit(new SubStatus({ entityId: 4, text: 'sub' }))).toThrowError(
      new TypeError('Unexpected provider snapshot type')
    );
    expect(() => binding.submit(new Location({ entityId: 4, x: 1, y: 2 }) as never)).toThrowError(
      new TypeError('Unexpected provider snapshot type')
    );
    expect(() => binding.submit({ entityId: 4, text: 'plain' } as unknown as Status)).toThrowError(
      new TypeError('Unexpected provider snapshot type')
    );
    expect(submit).not.toHaveBeenCalled();
  });

  it('should forward invalidate keys and results and flush calls', () => {
    const { probe, session } = createSessionWithProbe();
    const invalidate = vi.spyOn(probe, 'invalidate');
    const flush = vi.spyOn(probe, 'flush');
    const binding = new ProviderSnapshotBinding(session, Status, snapshotOptions);

    expect(binding.invalidate(0)).toBe(true);
    probe.nextInvalidateResult = false;
    expect(binding.invalidate(123_456)).toBe(false);
    expect(invalidate).toHaveBeenNthCalledWith(1, Status, 0);
    expect(invalidate).toHaveBeenNthCalledWith(2, Status, 123_456);

    binding.flush();
    binding.flush();
    expect(flush).toHaveBeenCalledTimes(2);
  });

  it('should bind through a provider sender handle', () => {
    const { probe, session } = createSessionWithProbe();
    const bind = vi.spyOn(probe, 'bind');
    const getProviderSender = vi.fn(() => session);
    const handle: ProviderSender<typeof Status> = { getProviderSender };

    const binding = ProviderSnapshotBinder.bind(handle, Status, snapshotOptions);

    expect(getProviderSender).toHaveBeenCalledOnce();
    expect(bind).toHaveBeenCalledExactlyOnceWith(Status, SnapshotStrategy, snapshotOptions);
    expect(binding.submit(new Status({ entityId: 2, text: 'bound' }))).toBe(DeliveryStatus.Stored);
  });
});
