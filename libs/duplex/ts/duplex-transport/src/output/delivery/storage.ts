import type { Bundle, DeliveryStrategy } from '@typeport/duplex-strategy';

import { Route } from '../../frame/route.js';

export interface Binding {
  readonly id: symbol;
  readonly strategy: DeliveryStrategy;
  readonly route: Route;
  readonly bundle: Bundle;
  readonly limit: number;
}

export interface PendingFrame {
  readonly binding: Binding;
  readonly key: number;
  readonly bytes: Uint8Array;
  /** The position in the peer's ordered output that must be sent before this frame. */
  orderedEnd: number | undefined;
}

/** The frames the strategies refer to with opaque symbols. */
export class DeliveryStorage {
  readonly #frames = new Map<symbol, PendingFrame>();
  #bytes = 0;

  get pendingBytes(): number {
    return this.#bytes;
  }

  get(id: symbol): PendingFrame | undefined {
    return this.#frames.get(id);
  }

  hasPending(strategy: DeliveryStrategy): boolean {
    for (const frame of this.#frames.values()) if (frame.binding.strategy === strategy) return true;

    return false;
  }

  /** A custom strategy can keep several frames for one key, but can replace at most one. */
  getReplacementLimit(binding: Binding, key: number): number {
    let bytes = 0;

    for (const frame of this.#frames.values()) {
      if (frame.binding !== binding || frame.key !== key) continue;
      bytes = Math.max(bytes, frame.bytes.length);
    }

    return bytes;
  }

  add(id: symbol, frame: PendingFrame): void {
    this.#frames.set(id, frame);
    this.#bytes += frame.bytes.length;
  }

  remove(id: symbol): PendingFrame | undefined {
    const frame = this.#frames.get(id);

    if (frame === undefined) return undefined;
    this.#frames.delete(id);
    this.#bytes -= frame.bytes.length;

    return frame;
  }

  advanceBoundaries(route: Route, size: number): void {
    for (const frame of this.#frames.values()) {
      if (frame.orderedEnd === undefined || !Route.equals(route, frame.binding.route)) continue;
      frame.orderedEnd += size;
    }
  }

  releaseRoute(route: Route): void {
    for (const [id, frame] of this.#frames) if (Route.equals(frame.binding.route, route)) this.remove(id);
  }

  clear(): void {
    this.#frames.clear();
    this.#bytes = 0;
  }
}
