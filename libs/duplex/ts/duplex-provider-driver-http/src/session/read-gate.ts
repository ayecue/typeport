import { Signal } from './signal.js';

export class ReadGate {
  readonly #signal = new Signal();
  #isPaused = false;

  get isPaused(): boolean {
    return this.#isPaused;
  }

  pause(): void {
    this.#isPaused = true;
  }

  resume(): void {
    this.#isPaused = false;
    this.#signal.notify();
  }

  async wait(cancellation: AbortSignal): Promise<void> {
    while (this.#isPaused && !cancellation.aborted) await this.#signal.wait(cancellation);
  }
}
