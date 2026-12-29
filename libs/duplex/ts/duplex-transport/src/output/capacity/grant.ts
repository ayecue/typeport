/** Grants each endpoint a turn in which it can write once. */
export class WriteTurnTracker {
  #turnCounter = 0;
  /** The turn counter when the current endpoint's turn began. Each turn can accept at most one write. */
  #turn: number | undefined;
  #nextEndpoint = 0;

  get turnCounter(): number {
    return this.#turnCounter;
  }

  get isInTurn(): boolean {
    return this.#turn !== undefined;
  }

  /** Outside a turn any writer can proceed. */
  get permitsWrite(): boolean {
    return this.#turn === undefined || this.#turn === this.#turnCounter;
  }

  /** The index of the endpoint that gets the first turn of the next pass. */
  get nextEndpoint(): number {
    return this.#nextEndpoint;
  }

  setNextEndpoint(index: number): void {
    this.#nextEndpoint = index;
  }

  beginTurn(): void {
    this.#turn = this.#turnCounter;
  }

  consumeTurn(): void {
    this.#turnCounter++;
  }

  endTurn(): void {
    this.#turn = undefined;
  }
}
