import { afterEach, expect, it, vi } from 'vitest';

import { Bundle, ChannelError } from '../../src/index.js';
import { DeliveryRegistry } from '../../src/output/delivery/registry.js';
import { AdvanceQueue } from '../support/deadlines.js';
import { FirstValue } from '../support/first-value.js';
import { ReleaseHook } from '../support/release-hook.js';
import { captureReportedErrors } from '../support/reported-errors.js';
import { PROVIDER_ROUTE as route } from '../support/egress.js';

afterEach(() => {
  vi.restoreAllMocks();
});

it('should_select_only_after_the_advance_callback_returns', () => {
  const registry = new DeliveryRegistry();
  const strategy = new AdvanceQueue();
  const output = { getProgress: () => undefined, append: vi.fn() };

  registry.register(strategy);
  registry.bind(route, 1, Bundle.COMMON, AdvanceQueue, 80);
  registry.offer(route, 1, 1, Uint8Array.of(1), 0, () => 0);
  strategy.onAdvance = () => registry.select(80, output);

  registry.advance(10);
  expect(output.append).not.toHaveBeenCalled();
  expect(registry.isReady).toBe(true);
  registry.select(80, output);
  expect(output.append).toHaveBeenCalledExactlyOnceWith(route, Bundle.COMMON, Uint8Array.of(1));
  expect(registry.pendingBytes).toBe(0);
});

it.each([1, 2])('should_preserve_the_replacement_binding_during_release (type %i)', (type) => {
  const registry = new DeliveryRegistry();
  const strategy = new ReleaseHook(() => {
    expect(registry.pendingBytes).toBe(0);
    registry.bind(route, type, Bundle.COMMON, ReleaseHook, 80);
    registry.offer(route, type, 1, Uint8Array.of(2, 3), 0, () => 0);
  });

  registry.register(strategy);
  registry.bind(route, 1, Bundle.COMMON, ReleaseHook, 80);
  registry.offer(route, 1, 1, Uint8Array.of(1), 0, () => 0);
  registry.release(route);
  expect(registry.getLimit(route, type, 1)).toBe(80);
  expect(registry.pendingBytes).toBe(2);
  expect(registry.invalidate(route, type, 1)).toBe(true);
  expect(registry.pendingBytes).toBe(0);
});

it('should_skip_an_offer_if_advance_replaces_the_binding', () => {
  const registry = new DeliveryRegistry();
  const strategy = new FirstValue();
  const offer = vi.spyOn(strategy, 'offer');

  registry.register(strategy);
  registry.bind(route, 1, Bundle.COMMON, FirstValue, 80);
  vi.spyOn(strategy, 'advance').mockImplementationOnce(() => {
    registry.release(route);
    registry.bind(route, 1, Bundle.COMMON, FirstValue, 40);
  });
  Object.defineProperty(strategy, 'deadline', { value: 0 });
  expect(() => registry.offer(route, 1, 1, Uint8Array.of(1), 0, () => 0)).toThrow(ChannelError);
  expect(offer).not.toHaveBeenCalled();
  expect(registry.pendingBytes).toBe(0);
  expect(registry.offer(route, 1, 1, Uint8Array.of(2), 1, () => 0)).toBe('stored');
});

it('should_abandon_a_binding_when_its_route_ends_inside_bind', () => {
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

it('should_release_partial_strategy_state_when_binding_throws', () => {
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

it.each(['release', 'clear'] as const)('should_finish_teardown_after_a_throwing_hook (%s)', (operation) => {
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
  registry.offer(route, 2, 1, Uint8Array.of(1), 0, () => 0);
  if (operation === 'clear') registry.clear();
  else registry.release(route);
  expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
  expect(release).toHaveBeenCalledTimes(2);
  expect(registry.pendingBytes).toBe(0);
  expect(() => registry.getLimit(route, 1, 1)).toThrow();
  expect(() => registry.getLimit(route, 2, 1)).toThrow();
});
