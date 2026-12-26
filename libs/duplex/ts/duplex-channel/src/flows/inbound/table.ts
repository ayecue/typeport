import type { IncomingFlow } from './flow.js';

const DENSE_ID_LIMIT = 1 << 16;

export class IncomingFlowTable {
  static readonly #checkPendingWrite = (flow: IncomingFlow): boolean => flow.hasPendingWrite;
  static readonly #checkPendingBuilder = (flow: IncomingFlow): boolean => flow.hasPendingBuilder;

  readonly #busyLimit: number;
  #dense: (IncomingFlow | undefined)[] = [];
  #sparse: Map<number, IncomingFlow> | undefined;
  #size = 0;
  #readyCount = 0;
  #buildCursor = 0;

  constructor(busyLimit: number) {
    this.#busyLimit = busyLimit;
  }

  get hasPendingWrite(): boolean {
    return this.#hasMatchingFlow(IncomingFlowTable.#checkPendingWrite);
  }

  get hasPendingBuilder(): boolean {
    return this.#hasMatchingFlow(IncomingFlowTable.#checkPendingBuilder);
  }

  canHandle(): boolean {
    return this.busyCount < this.#busyLimit;
  }

  #hasMatchingFlow(predicate: (flow: IncomingFlow) => boolean): boolean {
    for (const flow of this.#dense) if (flow && predicate(flow)) return true;
    if (this.#sparse) for (const flow of this.#sparse.values()) if (predicate(flow)) return true;

    return false;
  }

  resumeBuilder(): boolean {
    const dense = this.#dense;

    for (let slotsToCheck = dense.length; slotsToCheck > 0; slotsToCheck--) {
      if (this.#buildCursor >= dense.length) this.#buildCursor = 0;
      if (dense[this.#buildCursor++]?.resumeBuilder()) return true;
    }

    if (this.#sparse !== undefined) for (const flow of this.#sparse.values()) if (flow.resumeBuilder()) return true;

    return false;
  }

  resumeWrite(): boolean {
    return this.#hasMatchingFlow((flow) => {
      if (!flow.hasPendingWrite) return false;
      flow.resumeWrite();

      return true;
    });
  }

  get size(): number {
    return this.#size;
  }

  get busyCount(): number {
    return this.#size - this.#readyCount;
  }

  countWaitingForCredit(): number {
    let count = 0;

    for (const flow of this.#dense) if (flow?.itemWriter?.isWaitingForCredit === true) count++;
    if (this.#sparse !== undefined) {
      for (const flow of this.#sparse.values()) if (flow.itemWriter?.isWaitingForCredit === true) count++;
    }

    return count;
  }

  handleBusy(flow: IncomingFlow): void {
    if (this.get(flow.exchangeId) !== flow) return;
    this.#readyCount--;
  }

  get(exchangeId: number): IncomingFlow | undefined {
    return exchangeId < DENSE_ID_LIMIT ? this.#dense[exchangeId] : this.#sparse?.get(exchangeId);
  }

  add(flow: IncomingFlow): void {
    if (flow.exchangeId < DENSE_ID_LIMIT) this.#dense[flow.exchangeId] = flow;
    else (this.#sparse ??= new Map()).set(flow.exchangeId, flow);
    this.#size++;
    this.#readyCount++;
  }

  remove(flow: IncomingFlow): void {
    if (this.get(flow.exchangeId) !== flow) return;
    if (flow.exchangeId < DENSE_ID_LIMIT) this.#dense[flow.exchangeId] = undefined;
    else this.#sparse!.delete(flow.exchangeId);
    this.#size--;
  }

  listFlows(): IncomingFlow[] {
    const flows = this.#dense.filter((flow) => flow !== undefined);

    if (this.#sparse !== undefined) flows.push(...this.#sparse.values());

    return flows;
  }

  drain(): IncomingFlow[] {
    const flows = this.listFlows();

    this.#dense = [];
    this.#sparse = undefined;
    this.#size = 0;
    this.#readyCount = 0;

    return flows;
  }
}
