import { MAX_BUFFERED_BYTES, DeliveryStatus, type DeliverySubmission } from '@typeport/duplex-strategy';

import { ErrorCode } from '@typeport/duplex-core';
import { ChannelError } from '../../errors/channel.js';
import type { Binding, DeliveryStorage } from './storage.js';

/** A driver capacity check can re-enter the transport and change the proposed replacement. */
export class SubmissionCandidate {
  readonly #storage: DeliveryStorage;
  readonly #binding: Binding;
  readonly #key: number;
  readonly #bytes: Uint8Array;
  readonly #isBound: () => boolean;
  readonly #getOutputBytes: () => number;
  #isActive = true;
  #previous: symbol | undefined;
  #commit: ((handle: symbol) => void) | undefined;

  constructor(
    storage: DeliveryStorage,
    binding: Binding,
    key: number,
    bytes: Uint8Array,
    isBound: () => boolean,
    getOutputBytes: () => number
  ) {
    this.#storage = storage;
    this.#binding = binding;
    this.#key = key;
    this.#bytes = bytes;
    this.#isBound = isBound;
    this.#getOutputBytes = getOutputBytes;
  }

  submit(now: number): DeliveryStatus {
    const binding = this.#binding;
    const key = this.#key;
    const bytes = this.#bytes;
    const submission: DeliverySubmission = {
      binding: binding.id,
      key,
      now,
      bytes: bytes.length,
      store: (commit, previous) => this.#store(commit, previous),
      reject: SubmissionCandidate.#reject
    };

    try {
      binding.strategy.submit(submission);
    } finally {
      this.#isActive = false;
    }

    const commit = this.#commit;
    const previous = this.#previous;

    if (commit === undefined) throw ChannelError.createUnavailable();

    const outputBytes = this.#getOutputBytes();

    this.#validate(previous, outputBytes);

    const handle = Symbol();

    commit(handle);
    // A callback that ends the binding or invalidates the previous handle cannot restore it.
    this.#validate(previous, outputBytes);

    const previousFrame = previous === undefined ? undefined : this.#storage.remove(previous);

    this.#storage.add(handle, { binding, key, bytes, orderedEnd: previousFrame?.orderedEnd });

    return previousFrame === undefined ? DeliveryStatus.Stored : DeliveryStatus.Replaced;
  }

  #store(commit: (handle: symbol) => void, previous?: symbol): void {
    if (!this.#isActive || this.#commit !== undefined) throw ChannelError.createUnavailable();
    if (typeof commit !== 'function') throw new TypeError('DeliverySubmission.store requires a commit callback');
    this.#validate(previous, this.#getOutputBytes());
    if (this.#commit !== undefined) throw ChannelError.createUnavailable();
    this.#previous = previous;
    this.#commit = commit;
  }

  #validate(id: symbol | undefined, outputBytes: number): void {
    const current = id === undefined ? undefined : this.#storage.get(id);

    if (!this.#isBound() || (id !== undefined && (current?.binding !== this.#binding || current.key !== this.#key)))
      throw ChannelError.createUnavailable();

    const growth = this.#bytes.length - (current?.bytes.length ?? 0);
    const strategyBytes = this.#storage.pendingBytes + growth;

    if (growth <= 0 || (strategyBytes < MAX_BUFFERED_BYTES && outputBytes + strategyBytes <= MAX_BUFFERED_BYTES))
      return;
    SubmissionCandidate.#reject();
  }

  static #reject(this: void): never {
    throw ChannelError.reject(ErrorCode.Overload);
  }
}
