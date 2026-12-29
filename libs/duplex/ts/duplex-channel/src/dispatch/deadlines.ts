import { Deadline } from '@typeport/duplex-transport/endpoint';
import type { Scheduler } from '@typeport/duplex-transport';
import type { IncomingFlowTable } from '../flows/inbound/table.js';

/** Shares one timer among the requests of a channel. */
export class DeadlineTimer {
  readonly #scheduler: Scheduler;
  readonly #flows: IncomingFlowTable;
  #timer: Deadline | undefined;

  constructor(scheduler: Scheduler, flows: IncomingFlowTable) {
    this.#scheduler = scheduler;
    this.#flows = flows;
  }

  getTime(): number {
    return this.#scheduler.getTime();
  }

  scheduleDeadline(at: number): void {
    const timer = (this.#timer ??= new Deadline(this.#scheduler, () => this.#handleDeadline()));

    if (timer.time <= at) return;

    const now = this.#scheduler.getTime();

    // A custom clock can schedule an earlier deadline during getTime().
    if (timer.time <= at) return;
    timer.schedule(at, at - now);
  }

  clear(): void {
    this.#timer?.clear();
  }

  #handleDeadline(): void {
    const flows = this.#flows;
    const now = this.#scheduler.getTime();
    let next: number | undefined;

    for (const flow of flows.listFlows()) {
      if (flows.get(flow.exchangeId) !== flow) continue;
      if (flow.deadline !== undefined && flow.deadline <= now) flow.handleDeadline();
      if (flows.get(flow.exchangeId) !== flow || flow.deadline === undefined) continue;
      next = Math.min(next ?? Infinity, flow.deadline);
    }

    if (next === undefined) return;
    this.scheduleDeadline(next);
  }
}
