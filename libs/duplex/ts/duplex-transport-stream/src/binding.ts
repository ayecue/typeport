import { Duplex, Readable, Writable } from 'node:stream';

import type { Cleanup } from './lifecycle/cleanup.js';

export interface StreamSocket extends Duplex {
  setNoDelay(noDelay?: boolean): this;
}

export class StreamBinding {
  // Two PassThrough streams can connect opposite directions in the same process.
  static readonly #inputs = new WeakMap<object, StreamBinding>();
  static readonly #outputs = new WeakMap<object, StreamBinding>();
  #activeWrites = 0;
  #disposed = false;

  constructor(
    readonly cleanup: Cleanup,
    readonly input: Readable,
    readonly output: Writable,
    readonly owned = false
  ) {
    if (typeof owned !== 'boolean') throw new TypeError('Expected boolean stream ownership');
    if (!(input instanceof Readable) || !(output instanceof Writable)) throw new TypeError('Expected Node streams');
    if (input.readableEncoding !== null || input.readableObjectMode || output.writableObjectMode)
      throw new TypeError('Expected binary streams');
    if (
      StreamBinding.#inputs.has(input) ||
      StreamBinding.#outputs.has(output) ||
      this.#conflicts(input, StreamBinding.#outputs.get(input)) ||
      this.#conflicts(output, StreamBinding.#inputs.get(output))
    )
      throw new TypeError('Stream already in use');
    StreamBinding.#inputs.set(input, this);
    StreamBinding.#outputs.set(output, this);
  }

  static isSocket(stream: unknown): stream is StreamSocket {
    return stream instanceof Duplex && 'setNoDelay' in stream && typeof stream.setNoDelay === 'function';
  }

  #conflicts(stream: Readable | Writable, other?: StreamBinding): boolean {
    return other !== undefined && (this.owned || other.owned || StreamBinding.isSocket(stream));
  }

  get hasPendingWrites(): boolean {
    return this.#activeWrites !== 0;
  }

  beginWrite(): void {
    this.#activeWrites++;
  }

  finishWrite(): void {
    this.#activeWrites--;
    if (!this.#disposed || this.hasPendingWrites) return;
    this.#release();
  }

  #release(): void {
    StreamBinding.#inputs.delete(this.input);
    StreamBinding.#outputs.delete(this.output);
  }

  dispose(): void {
    if (this.#disposed) return;
    this.#disposed = true;
    // Node can call a borrowed pipe's final write callback long after unsubscribe.
    if (!this.hasPendingWrites) this.#release();
    if (!this.owned) return;
    this.cleanup.run(
      () => this.input.destroy(),
      () => {
        if (Object.is(this.input, this.output)) return;
        this.output.destroy();
      }
    );
  }
}
