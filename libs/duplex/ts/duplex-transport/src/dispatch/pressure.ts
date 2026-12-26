const PAUSE_THRESHOLD = 4096;
const RESUME_THRESHOLD = 1024;

export interface ReadControl {
  pauseReading(): void;
  resumeReading(): void;
}

/** Pauses reading while too much work waits. */
export class ReadPressure {
  readonly #reads: ReadControl;
  #isPaused = false;

  constructor(reads: ReadControl) {
    this.#reads = reads;
  }

  get isPaused(): boolean {
    return this.#isPaused;
  }

  /** Returns true if reading paused. */
  tryPause(queuedCount: number): boolean {
    if (queuedCount <= PAUSE_THRESHOLD || this.#isPaused) return false;
    this.#isPaused = true;
    this.#reads.pauseReading();

    return true;
  }

  canResume(queuedCount: number): boolean {
    return this.#isPaused && queuedCount < RESUME_THRESHOLD;
  }

  tryResume(queuedCount: number): void {
    if (!this.canResume(queuedCount)) return;
    this.#isPaused = false;
    this.#reads.resumeReading();
  }
}
