export const INITIAL_CREDIT = 1;

const RECEIVE_WINDOW_BYTES = 1024 * 1024;
const ASSUMED_ITEM_SIZE = 4 * 1024;

export class ReceiveWindow {
  readonly #maxWindow: number;
  readonly #itemSize: number | undefined;
  #largestItemSize = 0;
  #needsResize = false;
  #window: number;
  #remainingCredit = INITIAL_CREDIT;
  #active = true;

  constructor(maxWindow: number, itemSize: number | undefined) {
    this.#maxWindow = Math.max(maxWindow, 1);
    this.#itemSize = itemSize;
    this.#window = this.#getWindow(itemSize ?? ASSUMED_ITEM_SIZE);
  }

  get isActive(): boolean {
    return this.#active;
  }

  close(): void {
    this.#active = false;
  }

  recordReceipt(bytes: number): void {
    if (this.#itemSize !== undefined || bytes <= this.#largestItemSize) return;
    this.#largestItemSize = bytes;
    this.#needsResize = true;
  }

  getInitialGrant(): number {
    return this.#grant();
  }

  ackItem(): number {
    if (this.#remainingCredit > 0) this.#remainingCredit--;
    if (this.#needsResize) {
      this.#window = this.#getWindow(this.#largestItemSize);
      this.#needsResize = false;
    }

    if (this.#remainingCredit > Math.floor(this.#window / 2)) return 0;

    return this.#grant();
  }

  #grant(): number {
    if (!this.#active) return 0;

    const count = this.#window - this.#remainingCredit;

    if (count <= 0) return 0;
    this.#remainingCredit = this.#window;

    return count;
  }

  #getWindow(itemSize: number): number {
    return Math.min(Math.max(Math.floor(RECEIVE_WINDOW_BYTES / Math.max(itemSize, 1)), 1), this.#maxWindow);
  }
}
