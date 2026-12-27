import { DeliveryStatus } from '@typeport/duplex-strategy';
import { ClientSession } from '@typeport/duplex-client-strategy';
import type { ClientSender } from '@typeport/duplex-client-strategy';
import { SnapshotStrategy } from '@typeport/duplex-strategy-snapshot';
import { describe, expect, it, vi } from 'vitest';

import { Position } from '../../duplex-channel/test/tracking.client.generated.js';
import { ClientSnapshotBinding, ClientSnapshotBinder } from '../src/index.js';
import { createSessionWithProbe, snapshotOptions } from './support/binding.js';

describe('ClientSnapshotBinding', () => {
  it('should require a client session instance rather than a structural lookalike', () => {
    const { session } = createSessionWithProbe();
    const lookalike = {
      connection: session.connection,
      version: session.version,
      maxMessage: session.maxMessage,
      bind: vi.fn(),
      submit: vi.fn(),
      invalidate: vi.fn(),
      flush: vi.fn()
    } as unknown as ClientSession<typeof Position>;

    expect(() => new ClientSnapshotBinding(lookalike, Position, snapshotOptions)).toThrowError(
      new TypeError('Expected a client sender')
    );
    expect(lookalike.bind).not.toHaveBeenCalled();
    expect(() => new ClientSnapshotBinding(session, Position, snapshotOptions)).not.toThrow();
  });

  it('should bind its type with the snapshots strategy at construction', () => {
    const { probe, session } = createSessionWithProbe();
    const bind = vi.spyOn(probe, 'bind');

    new ClientSnapshotBinding(session, Position, snapshotOptions);

    expect(bind).toHaveBeenCalledExactlyOnceWith(Position, SnapshotStrategy, snapshotOptions);
  });

  it('should propagate a rejected strategy binding from construction', () => {
    const { probe, session } = createSessionWithProbe();
    const failure = new RangeError('snapshot keys exceed limit');

    vi.spyOn(probe, 'bind').mockImplementation(() => {
      throw failure;
    });

    expect(() => new ClientSnapshotBinding(session, Position, snapshotOptions)).toThrow(failure);
  });

  it('should forward submissions and return session statuses', () => {
    const { probe, session } = createSessionWithProbe();
    const submit = vi.spyOn(probe, 'submit');
    const binding = new ClientSnapshotBinding(session, Position, snapshotOptions);
    const message = new Position({ entityId: 7, text: 'first' });

    expect(binding.submit(message)).toBe(DeliveryStatus.Stored);
    probe.nextSubmissionStatus = DeliveryStatus.Replaced;
    expect(binding.submit(message)).toBe(DeliveryStatus.Replaced);
    expect(submit).toHaveBeenNthCalledWith(1, message);
    expect(submit).toHaveBeenNthCalledWith(2, message);
    expect(submit).toHaveBeenCalledTimes(2);
  });

  it('should reject subclass and non instance submissions before reaching the sender', () => {
    class SubPosition extends Position {}

    const { probe, session } = createSessionWithProbe();
    const submit = vi.spyOn(probe, 'submit');
    const binding = new ClientSnapshotBinding(session, Position, snapshotOptions);

    expect(() => binding.submit(new SubPosition({ entityId: 7, text: 'sub' }))).toThrowError(
      new TypeError('Unexpected client snapshot type')
    );
    expect(() => binding.submit({ entityId: 7, text: 'plain' } as unknown as Position)).toThrowError(
      new TypeError('Unexpected client snapshot type')
    );
    expect(() => binding.submit(Object.create(null) as Position)).toThrowError(
      new TypeError('Unexpected client snapshot type')
    );
    expect(submit).not.toHaveBeenCalled();
  });

  it('should forward invalidate keys and results and flush calls', () => {
    const { probe, session } = createSessionWithProbe();
    const invalidate = vi.spyOn(probe, 'invalidate');
    const flush = vi.spyOn(probe, 'flush');
    const binding = new ClientSnapshotBinding(session, Position, snapshotOptions);

    expect(binding.invalidate(0)).toBe(true);
    probe.nextInvalidateResult = false;
    expect(binding.invalidate(0xffff_ffff)).toBe(false);
    expect(invalidate).toHaveBeenNthCalledWith(1, Position, 0);
    expect(invalidate).toHaveBeenNthCalledWith(2, Position, 0xffff_ffff);

    binding.flush();
    expect(flush).toHaveBeenCalledOnce();
  });

  it('should bind through a client sender handle', () => {
    const { probe, session } = createSessionWithProbe();
    const bind = vi.spyOn(probe, 'bind');
    const getClientSender = vi.fn(() => session);
    const handle: ClientSender<typeof Position> = { getClientSender };

    const binding = ClientSnapshotBinder.bind(handle, Position, snapshotOptions);

    expect(getClientSender).toHaveBeenCalledOnce();
    expect(bind).toHaveBeenCalledExactlyOnceWith(Position, SnapshotStrategy, snapshotOptions);
    expect(binding.submit(new Position({ entityId: 2, text: 'bound' }))).toBe(DeliveryStatus.Stored);
  });

  it('should reject a sender handle whose getter returns a non session', () => {
    const handle = {
      getClientSender: () => ({ submit: vi.fn() })
    } as unknown as ClientSender<typeof Position>;

    expect(() => ClientSnapshotBinder.bind(handle, Position, snapshotOptions)).toThrowError(
      new TypeError('Expected a client sender')
    );
  });
});
