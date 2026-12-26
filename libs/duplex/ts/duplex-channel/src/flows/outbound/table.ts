import type { OutgoingFlow } from './flow.js';

export class OutgoingFlowTable {
  #flows: (OutgoingFlow | undefined)[] = [];
  #vacantIds: number[] = [];
  #size = 0;

  get size(): number {
    return this.#size;
  }

  countWaitingForCredit(): number {
    let count = 0;

    for (const flow of this.#flows) if (flow?.outbox?.isWaitingForCredit === true) count++;

    return count;
  }

  get nextId(): number {
    return this.#vacantIds.at(-1) ?? this.#flows.length;
  }

  get(exchangeId: number): OutgoingFlow | undefined {
    return this.#flows[exchangeId];
  }

  add(flow: OutgoingFlow): void {
    if (flow.exchangeId === this.#vacantIds.at(-1)) this.#vacantIds.pop();
    this.#flows[flow.exchangeId] = flow;
    this.#size++;
  }

  remove(flow: OutgoingFlow): void {
    if (this.#flows[flow.exchangeId] !== flow) return;
    this.#flows[flow.exchangeId] = undefined;
    this.#vacantIds.push(flow.exchangeId);
    this.#size--;
  }

  drain(): OutgoingFlow[] {
    const flows = this.#flows.filter((flow) => flow !== undefined);

    this.#flows = [];
    this.#vacantIds = [];
    this.#size = 0;

    return flows;
  }
}
