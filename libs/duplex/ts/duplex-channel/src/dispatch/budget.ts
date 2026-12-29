/** Limits the messages that wait for their handlers. */
export class InputBudget {
  readonly #limit: number;
  #count = 0;

  constructor(limit: number) {
    this.#limit = limit;
  }

  get isFull(): boolean {
    return this.#count >= this.#limit;
  }

  reserveInput(): void {
    this.#count++;
  }

  releaseInput(): void {
    this.#count--;
  }
}
