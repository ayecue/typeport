import { type Bundle, type DeliveryStrategy, Selection } from '@typeport/duplex-strategy';

import { Route } from '../../frame/route.js';
import type { Binding, DeliveryStorage } from './storage.js';

const MAX_SELECTED_FRAMES = 1024;

export interface DeliveryProgress {
  readonly orderedOffset: bigint;
  readonly orderedBytes: number;
  readonly isBlocked: boolean;
}

export interface DeliveryOutput {
  getProgress(peer: number): DeliveryProgress | undefined;
  append(route: Route, bundle: Bundle, bytes: Uint8Array): void;
}

/** Appends the frames one strategy selects for a batch. All of them belong to the same route. */
export class DeliverySelection {
  readonly #storage: DeliveryStorage;
  readonly #strategy: DeliveryStrategy;
  readonly #budget: number;
  readonly #output: DeliveryOutput;
  #isActive = true;
  #binding: Binding | undefined;
  #size = 0;
  #count = 0;

  constructor(storage: DeliveryStorage, strategy: DeliveryStrategy, budget: number, output: DeliveryOutput) {
    this.#storage = storage;
    this.#strategy = strategy;
    this.#budget = budget;
    this.#output = output;
  }

  get hasAcceptedFrames(): boolean {
    return this.#binding !== undefined;
  }

  /** Returns false if the strategy selected nothing. */
  run(): boolean {
    try {
      this.#strategy.select((id) => this.#select(id));
    } finally {
      this.#isActive = false;
    }

    return this.hasAcceptedFrames;
  }

  #select(id: symbol): Selection {
    if (!this.#isActive || this.#count >= MAX_SELECTED_FRAMES) return Selection.Full;

    const frame = this.#storage.get(id);

    if (frame === undefined || frame.binding.strategy !== this.#strategy) return Selection.Blocked;

    const { binding, bytes } = frame;
    const { route, bundle } = binding;

    // A replacement session can reuse all the numeric route fields during select.
    if (this.#binding !== undefined && (this.#binding.isReleased || !Route.equals(this.#binding.route, route)))
      return Selection.Blocked;
    if (this.#size > 0 && this.#size + bytes.length > this.#budget) return Selection.Full;

    const progress = this.#output.getProgress(Route.getPeerKey(route));

    if (progress !== undefined) {
      if (this.#binding === undefined) {
        frame.orderedEnd ??= progress.orderedOffset + BigInt(progress.orderedBytes);
        if (progress.isBlocked || progress.orderedOffset < frame.orderedEnd) return Selection.Blocked;
      } else if (progress.orderedBytes > 0) {
        // An ordered write between calls to include ends the contiguous selection.
        return Selection.Full;
      }
    }

    this.#binding ??= binding;
    this.#size += bytes.length;
    this.#count++;
    this.#storage.remove(id);
    this.#output.append(route, bundle, bytes);

    return Selection.Accepted;
  }
}
