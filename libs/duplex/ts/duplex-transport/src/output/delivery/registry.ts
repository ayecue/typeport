import {
  MAX_BUFFERED_BYTES,
  type Bundle,
  DeliveryStatus,
  type DeliveryStrategy,
  type StrategyType
} from '@typeport/duplex-strategy';
import { handleError } from '@typeport/handle-error';

import { ChannelError } from '../../errors/channel.js';
import { Route } from '../../frame/route.js';
import { SubmissionCandidate } from './candidate.js';
import { DeliverySelection, type DeliveryOutput } from './selection.js';
import { DeliveryStorage, type Binding } from './storage.js';

const MAX_KEY = 0xffff_ffff;

enum AdvanceDisposition {
  Normal,
  WriteDuringAdvance,
  AdvanceDue,
  SkipRepeat
}

interface Advance {
  advancedThrough: number;
  status: AdvanceDisposition;
}

export class DeliveryRegistry {
  static readonly #registeredStrategies = new WeakSet<DeliveryStrategy>();

  readonly #strategies: DeliveryStrategy[] = [];
  readonly #advances = new Map<DeliveryStrategy, Advance>();
  readonly #strategySet = new Set<DeliveryStrategy>();
  readonly #bindings = new Map<number, Map<number, Binding>>();
  readonly #storage = new DeliveryStorage();
  #cursor = 0;

  register(strategy: DeliveryStrategy): void {
    if (
      DeliveryRegistry.#registeredStrategies.has(strategy) ||
      this.#strategies.some((entry) => entry.constructor === strategy.constructor)
    )
      throw new TypeError('Strategy already registered');
    DeliveryRegistry.#registeredStrategies.add(strategy);
    this.#strategies.push(strategy);
  }

  getStats<T>(type: StrategyType<unknown, T>): T | undefined {
    return this.#strategies.find((strategy) => strategy.constructor === type)?.getStats() as T | undefined;
  }

  get pendingBytes(): number {
    return this.#storage.pendingBytes;
  }

  getDeadline(): number {
    let deadline = Infinity;

    for (const strategy of this.#strategies) {
      const due = strategy.deadline;

      const last = this.#advances.get(strategy);

      if (last !== undefined && last.status !== AdvanceDisposition.AdvanceDue && due <= last.advancedThrough) continue;
      deadline = Math.min(deadline, due);
    }

    return deadline;
  }

  get isReady(): boolean {
    return this.pendingBytes !== 0 && this.#strategies.some((strategy) => strategy.isReady);
  }

  get isAdvancing(): boolean {
    return this.#strategySet.size !== 0;
  }

  bind<O>(route: Route, type: number, bundle: Bundle, implementation: StrategyType<O>, options: O): void {
    const strategy = this.#strategies.find((entry) => entry.constructor === implementation);
    const peer = Route.getPeerKey(route);
    const bindings = this.#bindings.get(peer) ?? new Map<number, Binding>();

    if (strategy === undefined || bindings.has(type)) throw ChannelError.createUnavailable();

    // A bind callback can end this session and install a new one with the same route.
    this.#bindings.set(peer, bindings);

    const id = Symbol();

    try {
      const limit = strategy.bind(id, options);

      if (
        this.#bindings.get(peer) !== bindings ||
        bindings.has(type) ||
        !Number.isSafeInteger(limit) ||
        limit < 1 ||
        limit > MAX_BUFFERED_BYTES
      ) {
        throw ChannelError.createUnavailable();
      }

      bindings.set(type, { id, strategy, route, bundle, limit, isReleased: false });
    } catch (error) {
      try {
        strategy.release(id);
      } catch (releaseError) {
        handleError(releaseError, strategy);
      }

      throw error;
    } finally {
      if (bindings.size === 0 && this.#bindings.get(peer) === bindings) this.#bindings.delete(peer);
    }
  }

  getLimit(route: Route, type: number, key: number, outputBytes?: number): number {
    if (!Number.isInteger(key) || key < 0 || key > MAX_KEY) throw new RangeError('Invalid delivery key');

    const binding = this.#requireBinding(route, type);

    if (outputBytes === undefined) return binding.limit;

    const available = Math.max(0, MAX_BUFFERED_BYTES - this.pendingBytes - Math.max(1, outputBytes));

    if (available >= binding.limit) return binding.limit;

    return Math.min(binding.limit, available + this.#storage.getReplacementLimit(binding, key));
  }

  getBindingId(route: Route, type: number): symbol {
    return this.#requireBinding(route, type).id;
  }

  submit(
    route: Route,
    type: number,
    key: number,
    bytes: Uint8Array,
    now: number,
    getOutputBytes: () => number
  ): DeliveryStatus {
    const binding = this.#requireBinding(route, type);
    const { strategy } = binding;
    const isBound = (): boolean => this.#findBinding(route, type) === binding;

    if (!this.isAdvancing) this.advance(now);
    else if (!this.#strategySet.has(strategy)) this.#advanceStrategy(strategy, now);

    if (!isBound()) throw ChannelError.createUnavailable();

    const previousDeadline = strategy.deadline;
    let status: DeliveryStatus | undefined;

    try {
      status = new SubmissionCandidate(this.#storage, binding, key, bytes, isBound, getOutputBytes).submit(now);

      return status;
    } finally {
      if (status !== undefined || strategy.deadline !== previousDeadline)
        this.#refreshDeadline(strategy, previousDeadline, status);
    }
  }

  /** Advances due strategies. The caller schedules the next deadline afterwards. */
  advance(now: number, isDeferred = false): void {
    if (this.isAdvancing) return;
    for (const strategy of this.#strategies) {
      try {
        this.#advanceStrategy(strategy, now);
      } catch (error) {
        if (!isDeferred) throw error;
        DeliveryRegistry.#reportFailure(strategy, error);
      }
    }
  }

  /** A host reporter can throw on a later microtask and terminate the process before submission. */
  static #reportFailure(strategy: DeliveryStrategy, error: unknown): void {
    try {
      if (handleError.invoke(strategy, error)) return;
    } catch (handlerError) {
      console.error(error, handlerError);

      return;
    }

    console.error(error);
  }

  // An advance can schedule its own flush. Repeating the advance on that flush alone could loop at the same deadline.
  handleWriteDuringAdvance(): void {
    for (const strategy of this.#strategySet) {
      const advance = this.#advances.get(strategy)!;

      if (advance.status !== AdvanceDisposition.Normal) continue;
      advance.status = AdvanceDisposition.WriteDuringAdvance;
    }
  }

  #advanceStrategy(strategy: DeliveryStrategy, now: number): void {
    const { deadline } = strategy;

    if (deadline > now) {
      this.#advances.delete(strategy);

      return;
    }

    // A stale deadline cannot schedule itself, but a later flush can still expire frames.
    const last = this.#advances.get(strategy);

    if (
      last !== undefined &&
      last.status !== AdvanceDisposition.AdvanceDue &&
      (now <= last.advancedThrough || (deadline <= last.advancedThrough && last.status !== AdvanceDisposition.Normal))
    )
      return;

    const advance: Advance = { advancedThrough: now, status: AdvanceDisposition.Normal };

    this.#advances.set(strategy, advance);
    this.#strategySet.add(strategy);

    let isActive = true;

    try {
      strategy.advance(now, (id) => {
        if (!isActive || this.#storage.get(id)?.binding.strategy !== strategy) return;
        this.#storage.remove(id);
      });
      // One immediate follow-up is enough. A callback can clear and recreate the same deadline on every call.
      if (last?.status === AdvanceDisposition.AdvanceDue && advance.status === AdvanceDisposition.AdvanceDue)
        advance.status = AdvanceDisposition.SkipRepeat;
    } catch (error) {
      advance.status = AdvanceDisposition.SkipRepeat;
      throw error;
    } finally {
      isActive = false;
      this.#strategySet.delete(strategy);
    }
  }

  #refreshDeadline(strategy: DeliveryStrategy, previousDeadline?: number, status?: DeliveryStatus): void {
    if (this.isAdvancing) {
      if (previousDeadline === undefined) return;
      // A submission to a sibling can schedule a flush of its own.
      this.handleWriteDuringAdvance();
    }

    if (this.#strategySet.has(strategy)) {
      const last = this.#advances.get(strategy)!;

      // The callback may have tested readiness before the first handle was stored.
      if (strategy.deadline !== previousDeadline || (status === DeliveryStatus.Stored && !strategy.isReady))
        last.status = AdvanceDisposition.AdvanceDue;
      else if (last.status !== AdvanceDisposition.AdvanceDue) last.status = AdvanceDisposition.SkipRepeat;

      return;
    }

    this.#advances.delete(strategy);
  }

  invalidate(route: Route, type: number, key: number): boolean {
    const binding = this.#findBinding(route, type);

    if (binding === undefined) return false;

    const { strategy } = binding;
    const id = strategy.invalidate(binding.id, key);

    if (id === undefined) return false;

    const frame = this.#storage.get(id);

    if (frame === undefined || frame.binding !== binding || frame.key !== key) return false;
    this.#refreshDeadline(strategy);
    this.#storage.remove(id);

    return true;
  }

  flush(route: Route): void {
    const bindings = this.#bindings.get(Route.getPeerKey(route));

    if (bindings === undefined) return;
    for (const binding of bindings.values()) {
      if (!Route.equals(binding.route, route)) continue;

      const { strategy } = binding;

      try {
        strategy.flush(binding.id);
      } finally {
        this.#refreshDeadline(strategy);
      }
    }
  }

  release(route: Route): void {
    const peer = Route.getPeerKey(route);
    const bindings = this.#bindings.get(peer);

    if (bindings === undefined) return;

    const bindingsToRelease: Binding[] = [];

    for (const [type, binding] of bindings) {
      if (!Route.equals(binding.route, route)) continue;
      bindings.delete(type);
      bindingsToRelease.push(binding);
    }

    if (bindings.size === 0) this.#bindings.delete(peer);
    this.#storage.releaseRoute(route);
    this.#releaseBindings(bindingsToRelease);
  }

  clear(): void {
    const bindingsToRelease: Binding[] = [];

    for (const bindings of this.#bindings.values())
      for (const binding of bindings.values()) bindingsToRelease.push(binding);
    this.#bindings.clear();
    this.#storage.clear();
    this.#releaseBindings(bindingsToRelease);
  }

  #releaseBindings(bindings: Binding[]): void {
    for (const binding of bindings) binding.isReleased = true;
    for (const { id, strategy } of bindings) {
      try {
        strategy.release(id);
      } catch (error) {
        handleError(error, strategy);
      } finally {
        this.#refreshDeadline(strategy);
      }
    }
  }

  /** Gives each ready strategy a turn until one selects a frame. */
  select(budget: number, output: DeliveryOutput, isDeferred = false): void {
    if (this.isAdvancing) return;

    const strategies = this.#strategies;

    for (let offset = 0; offset < strategies.length; offset++) {
      const index = (this.#cursor + offset) % strategies.length;
      const strategy = strategies[index]!;

      if (!strategy.isReady) continue;

      const selection = new DeliverySelection(this.#storage, strategy, budget, output);
      const last = this.#advances.get(strategy);
      const previousDeadline = last === undefined ? Infinity : strategy.deadline;
      const nextCursor = (index + 1) % strategies.length;

      try {
        if (!selection.run()) continue;
      } catch (error) {
        if (!isDeferred) {
          this.#cursor = nextCursor;
          throw error;
        }

        DeliveryRegistry.#reportFailure(strategy, error);
        // A failed strategy cannot prevent a sibling from filling an empty batch.
        if (!selection.hasAcceptedFrames) continue;
      }

      this.#cursor = nextCursor;
      if (last !== undefined) this.#updateAfterSelection(strategy, last, previousDeadline);

      return;
    }
  }

  #updateAfterSelection(strategy: DeliveryStrategy, last: Advance, previousDeadline: number): void {
    if (last.status !== AdvanceDisposition.Normal && last.status !== AdvanceDisposition.WriteDuringAdvance) return;

    const due = strategy.deadline;

    if (due > last.advancedThrough) return;
    // Only this strategy's remaining handles can require a second advance at the same deadline.
    if (due !== previousDeadline || this.#storage.hasPending(strategy)) this.#advances.delete(strategy);
    else last.status = AdvanceDisposition.SkipRepeat;
  }

  #findBinding(route: Route, type: number): Binding | undefined {
    const binding = this.#bindings.get(Route.getPeerKey(route))?.get(type);

    return binding !== undefined && Route.equals(binding.route, route) ? binding : undefined;
  }

  #requireBinding(route: Route, type: number): Binding {
    const binding = this.#findBinding(route, type);

    if (binding === undefined) throw ChannelError.createUnavailable();

    return binding;
  }
}
