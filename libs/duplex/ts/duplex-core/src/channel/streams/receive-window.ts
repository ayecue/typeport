import { ASSUMED_ITEM_SIZE, INITIAL_CREDIT, RECEIVE_WINDOW_BYTES } from '../../const.js';

export class ReceiveWindow {
  readonly #maxWindow: number;
  readonly #itemSize: number | undefined;
  #largestItemSize = 0;
  #needsResize = false;
  #window: number;
  #remainingCredit = INITIAL_CREDIT;

  constructor(maxWindow: number, itemSize: number | undefined) {
    this.#maxWindow = Math.max(maxWindow, 1);
    this.#itemSize = itemSize;
    this.#window = this.#getWindow(itemSize ?? ASSUMED_ITEM_SIZE);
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
    const count = this.#window - this.#remainingCredit;

    if (count <= 0) return 0;
    this.#remainingCredit = this.#window;

    return count;
  }

  #getWindow(itemSize: number): number {
    return Math.min(Math.max(Math.floor(RECEIVE_WINDOW_BYTES / Math.max(itemSize, 1)), 1), this.#maxWindow);
  }
}
