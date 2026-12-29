export interface WriteReceipt {
  readonly peer: number;
  completeWrite(): void;
}

export interface SubmissionOutput {
  hasOutput(peer: number): boolean;
}

/** Contains the receipts of writes that the driver hasn't completed. */
export class WriteReceiptSet {
  readonly #output: SubmissionOutput;
  #receipts: Set<WriteReceipt> | undefined;

  constructor(output: SubmissionOutput) {
    this.#output = output;
  }

  get isEmpty(): boolean {
    return !this.#receipts?.size;
  }

  add(receipt: WriteReceipt): void {
    (this.#receipts ??= new Set()).add(receipt);
  }

  remove(receipt: WriteReceipt): void {
    this.#receipts?.delete(receipt);
  }

  /** Removes the receipts of peers without remaining output. */
  takeReady(): WriteReceipt[] | undefined {
    if (this.#receipts === undefined) return undefined;

    let ready: WriteReceipt[] | undefined;

    for (const receipt of this.#receipts) {
      if (this.#output.hasOutput(receipt.peer)) continue;
      this.#receipts.delete(receipt);
      ready ??= [];
      ready.push(receipt);
    }

    return ready;
  }

  clear(): void {
    this.#receipts?.clear();
  }
}
