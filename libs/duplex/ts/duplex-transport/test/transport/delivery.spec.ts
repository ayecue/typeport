import { DeliveryStatus } from '@typeport/duplex-strategy';
import { describe, afterEach, expect, it, vi } from 'vitest';

import { Bundle, ChannelError } from '../../src/index.js';
import { Outbox } from '../../src/output/ordered/outbox.js';
import { DeliveryRegistry } from '../../src/output/delivery/registry.js';
import { AdvanceQueue } from '@typeport/duplex-test-support/harness/deadlines';
import { FirstValue } from '@typeport/duplex-test-support/harness/first-value';
import { ReleaseHook } from '@typeport/duplex-test-support/harness/release-hook';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';
import { PROVIDER_ROUTE as route } from '../support/egress.js';

describe('transport delivery', () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  it('should wait for the last ordered byte beyond the safe integer range', () => {
    const registry = new DeliveryRegistry();
    const outbox = new Outbox(0);
    const output = { getProgress: () => outbox.progress, append: vi.fn() };

    registry.register(new FirstValue());
    registry.bind(route, 1, Bundle.COMMON, FirstValue, 80);
    registry.submit(route, 1, 1, Uint8Array.of(42), 0, () => 0);
    outbox.orderedOffset = 2n ** 53n;
    outbox.frames.writeByte(1);
    outbox.append(route, 1, 1, 0);
    registry.select(80, output);
    expect(output.append).not.toHaveBeenCalled();
    outbox.frames.writeByte(2);
    outbox.append(route, 1, 2, 1);
    outbox.advanceSendPosition(1);
    registry.select(80, output);
    expect(output.append).toHaveBeenCalledExactlyOnceWith(route, Bundle.COMMON, Uint8Array.of(42));
  });

  it('should select only after the advance callback returns', () => {
    const registry = new DeliveryRegistry();
    const strategy = new AdvanceQueue();
    const output = { getProgress: () => undefined, append: vi.fn() };

    registry.register(strategy);
    registry.bind(route, 1, Bundle.COMMON, AdvanceQueue, 80);
    registry.submit(route, 1, 1, Uint8Array.of(1), 0, () => 0);
    strategy.onAdvance = () => registry.select(80, output);

    registry.advance(10);
    expect(output.append).not.toHaveBeenCalled();
    expect(registry.isReady).toBe(true);
    registry.select(80, output);
    expect(output.append).toHaveBeenCalledExactlyOnceWith(route, Bundle.COMMON, Uint8Array.of(1));
    expect(registry.pendingBytes).toBe(0);
  });

  it.each([1, 2])('should preserve the replacement binding during release (type %i)', (type) => {
    const registry = new DeliveryRegistry();
    const strategy = new ReleaseHook(() => {
      expect(registry.pendingBytes).toBe(0);
      registry.bind(route, type, Bundle.COMMON, ReleaseHook, 80);
      registry.submit(route, type, 1, Uint8Array.of(2, 3), 0, () => 0);
    });

    registry.register(strategy);
    registry.bind(route, 1, Bundle.COMMON, ReleaseHook, 80);
    registry.submit(route, 1, 1, Uint8Array.of(1), 0, () => 0);
    registry.release(route);
    expect(registry.getLimit(route, type, 1)).toBe(80);
    expect(registry.pendingBytes).toBe(2);
    expect(registry.invalidate(route, type, 1)).toBe(true);
    expect(registry.pendingBytes).toBe(0);
  });

  it('should skip a submission if advance replaces the binding', () => {
    const registry = new DeliveryRegistry();
    const strategy = new FirstValue();
    const submit = vi.spyOn(strategy, 'submit');

    registry.register(strategy);
    registry.bind(route, 1, Bundle.COMMON, FirstValue, 80);
    vi.spyOn(strategy, 'advance').mockImplementationOnce(() => {
      registry.release(route);
      registry.bind(route, 1, Bundle.COMMON, FirstValue, 40);
    });
    Object.defineProperty(strategy, 'deadline', { value: 0 });
    expect(() => registry.submit(route, 1, 1, Uint8Array.of(1), 0, () => 0)).toThrow(ChannelError);
    expect(submit).not.toHaveBeenCalled();
    expect(registry.pendingBytes).toBe(0);
    expect(registry.submit(route, 1, 1, Uint8Array.of(2), 1, () => 0)).toBe(DeliveryStatus.Stored);
  });

  it('should abandon a binding when its route ends inside bind', () => {
    const registry = new DeliveryRegistry();
    const strategy = new FirstValue();
    const release = vi.spyOn(strategy, 'release');

    registry.register(strategy);
    vi.spyOn(strategy, 'bind').mockImplementationOnce(() => {
      registry.release(route);
      registry.bind(route, 1, Bundle.COMMON, FirstValue, 40);

      return 80;
    });
    expect(() => registry.bind(route, 1, Bundle.COMMON, FirstValue, 80)).toThrow();
    expect(release).toHaveBeenCalledTimes(1);
    expect(registry.getLimit(route, 1, 1)).toBe(40);
  });

  it('should release partial strategy state when binding throws', () => {
    const registry = new DeliveryRegistry();
    const strategy = new FirstValue();
    const release = vi.spyOn(strategy, 'release');
    const bind = vi.spyOn(strategy, 'bind').mockImplementationOnce(() => {
      throw new Error('partial registration');
    });

    registry.register(strategy);
    expect(() => registry.bind(route, 1, Bundle.COMMON, FirstValue, 80)).toThrow('partial registration');
    expect(release).toHaveBeenCalledExactlyOnceWith(bind.mock.calls[0]![0]);
    registry.bind(route, 1, Bundle.COMMON, FirstValue, 80);
    expect(registry.getLimit(route, 1, 1)).toBe(80);
  });

  it.each(['release', 'clear'] as const)('should finish teardown after a throwing hook (%s)', (operation) => {
    const registry = new DeliveryRegistry();
    const failure = new Error('release');
    const { emit } = captureReportedErrors(failure);
    const strategy = new ReleaseHook(() => {
      throw failure;
    });
    const release = vi.spyOn(strategy, 'release');

    registry.register(strategy);
    registry.bind(route, 1, Bundle.COMMON, ReleaseHook, 80);
    registry.bind(route, 2, Bundle.COMMON, ReleaseHook, 80);
    registry.submit(route, 2, 1, Uint8Array.of(1), 0, () => 0);
    if (operation === 'clear') registry.clear();
    else registry.release(route);
    expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
    expect(release).toHaveBeenCalledTimes(2);
    expect(registry.pendingBytes).toBe(0);
    expect(() => registry.getLimit(route, 1, 1)).toThrow();
    expect(() => registry.getLimit(route, 2, 1)).toThrow();
  });
});
