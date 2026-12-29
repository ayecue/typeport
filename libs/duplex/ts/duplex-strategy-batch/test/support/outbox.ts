import type { OrderedQueues } from '@typeport/duplex-strategy';

export const FIRST = 1;
export const SECOND = 2;

export class MetadataOutbox {
  readonly #bundles: Array<{ readonly bundle: number; readonly bytes: number }> = [];

  static withFrames(frames: ReadonlyArray<readonly [number, number]>): MetadataOutbox {
    const outbox = new MetadataOutbox();

    for (const [bundle, bytes] of frames) outbox.#bundles.push({ bundle, bytes });

    return outbox;
  }

  get isEmpty(): boolean {
    return this.#bundles.length === 0;
  }

  get frontBundle(): number | undefined {
    return this.#bundles[0]?.bundle;
  }

  get singleBundle(): number | undefined {
    const first = this.#bundles[0]?.bundle;

    if (first === undefined) return undefined;
    for (const entry of this.#bundles) {
      if (entry.bundle !== first) return undefined;
    }

    return first;
  }

  get pendingBytes(): number {
    let total = 0;

    for (const entry of this.#bundles) total += entry.bytes;

    return total;
  }

  visitBundles(visit: (bundle: number) => boolean): void {
    for (const entry of this.#bundles) {
      if (!visit(entry.bundle)) break;
    }
  }

  consumeBundle(bundle: number): number {
    let consumed = 0;

    while (this.#bundles[0]?.bundle === bundle) consumed += this.#bundles.shift()!.bytes;

    return consumed;
  }
}

export class QueueSet implements OrderedQueues {
  constructor(readonly outboxes: readonly MetadataOutbox[]) {}

  get length(): number {
    return this.outboxes.length;
  }

  getFrontBundle(outbox: number): number | undefined {
    return this.outboxes[outbox]?.frontBundle;
  }

  getSingleBundle(outbox: number): number | undefined {
    return this.outboxes[outbox]?.singleBundle;
  }

  visitBundles(outbox: number, visit: (bundle: number) => boolean): void {
    this.outboxes[outbox]?.visitBundles(visit);
  }

  getPendingBytes(outbox: number): number {
    return this.outboxes[outbox]?.pendingBytes ?? 0;
  }

  isFragmenting(): boolean {
    return false;
  }
}
