import type { Readable } from 'node:stream';

export class ReadGate {
  #paused = false;

  constructor(private readonly input: Readable) {}

  readonly isPaused = (): boolean => this.#paused;

  pause(): void {
    this.#paused = true;
    this.input.pause();
  }

  resume(drain: () => void): void {
    if (!this.#paused) return;
    this.#paused = false;
    drain();
    if (this.#paused) return;
    this.input.resume();
  }
}
