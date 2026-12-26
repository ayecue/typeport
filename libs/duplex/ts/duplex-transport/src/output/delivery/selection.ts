import type { Bundle, DeliveryStrategy, Selection } from '@typeport/duplex-strategy';

import { Route } from '../../frame/route.js';
import type { Binding, DeliveryStorage, PendingFrame } from './storage.js';

const MAX_SELECTED_FRAMES = 1024;

export interface DeliveryProgress {
  readonly byteOffset: number;
  readonly queueBytes: number;
  readonly fragmented: boolean;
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
  #isSingle = false;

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
      // An exception doesn't withdraw the frames accepted before it.
      if (this.#binding !== undefined) this.#storage.advanceBoundaries(this.#binding.route, this.#size);
    }

    return this.hasAcceptedFrames;
  }

  #select(id: symbol): Selection {
    if (!this.#isActive || this.#count >= MAX_SELECTED_FRAMES) return 'full';

    const frame = this.#storage.get(id);

    if (frame === undefined || frame.binding.strategy !== this.#strategy) return 'blocked';

    const { binding, bytes } = frame;
    const { route, bundle } = binding;

    if (this.#binding !== undefined && !Route.equals(this.#binding.route, route)) return 'blocked';
    if (this.#isSingle || (this.#size > 0 && this.#size + bytes.length > this.#budget)) return 'full';
    if (this.#binding === undefined) {
      if (!this.#canPrecedeOrdered(frame)) return 'blocked';
      this.#binding = binding;
    }

    this.#size += bytes.length;
    this.#count++;
    this.#storage.remove(id);
    this.#output.append(route, bundle, bytes);

    return 'accepted';
  }

  /** The ordered output present when a strategy first selects the frame is sent before it. */
  #canPrecedeOrdered(frame: PendingFrame): boolean {
    const progress = this.#output.getProgress(Route.getPeerKey(frame.binding.route));

    if (progress === undefined) return true;
    frame.orderedEnd ??= progress.byteOffset + progress.queueBytes;
    if (progress.fragmented || progress.byteOffset < frame.orderedEnd) return false;
    this.#isSingle = true;

    return true;
  }
}
