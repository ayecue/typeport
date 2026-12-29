import { Selection } from '@typeport/duplex-strategy';
import { SnapshotStrategy, type DeliveryPolicy, type SnapshotLimits, type SnapshotOptions } from '../../src/index.js';

export class Rejection extends Error {}

export class SnapshotFixture {
  static readonly LIMITS: SnapshotLimits = { keys: 3, bytes: 100, updateBytes: 50 };
  static readonly MANUAL: SnapshotOptions = { limits: SnapshotFixture.LIMITS, maxAge: 100 };
  static readonly TIMED: SnapshotOptions = { ...SnapshotFixture.MANUAL, interval: 40 };

  readonly snapshots: SnapshotStrategy;
  readonly binding: symbol;
  readonly stores: { readonly previous: symbol | undefined; readonly handle: symbol }[] = [];
  failure: Error | undefined;

  constructor(options: SnapshotOptions = SnapshotFixture.MANUAL, policy?: DeliveryPolicy) {
    this.snapshots = new SnapshotStrategy(SnapshotFixture.LIMITS, policy);
    this.binding = this.addBinding(options);
  }

  addBinding(options: SnapshotOptions): symbol {
    const binding = Symbol('binding');

    this.snapshots.bind(binding, options);

    return binding;
  }

  submit(key: number, bytes: number, now: number, binding = this.binding): symbol {
    let commit: ((handle: symbol) => void) | undefined;
    let previous: symbol | undefined;

    this.snapshots.submit({
      binding,
      key,
      bytes,
      now,
      store: (callback, replacement) => {
        if (commit) throw new Error('Duplicate store');
        commit = callback;
        previous = replacement;
      },
      reject: () => {
        throw new Rejection();
      }
    });
    if (!commit) throw new Error('Missing store');
    if (this.failure) throw this.failure;

    const handle = Symbol(`${key}`);

    commit(handle);
    this.stores.push({ previous, handle });

    return handle;
  }

  advance(now: number): readonly symbol[] {
    const discarded: symbol[] = [];

    this.snapshots.advance(now, (handle) => discarded.push(handle));

    return discarded;
  }

  flush(): void {
    this.snapshots.flush(this.binding);
  }

  processSnapshots(operation: 'selection' | 'expiry', callback: (handle: symbol) => void): void {
    if (operation === 'expiry') return this.snapshots.advance(100, callback);
    this.snapshots.select((handle) => {
      callback(handle);

      return Selection.Accepted;
    });
  }

  selectAll(): readonly symbol[] {
    const selected: symbol[] = [];

    this.snapshots.select((handle) => {
      selected.push(handle);

      return Selection.Accepted;
    });

    return selected;
  }
}
