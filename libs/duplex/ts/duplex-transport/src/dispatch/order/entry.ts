import type { Work } from '../queue.js';

/** An endpoint's registration. Work without an owner belongs to the transport. */
export interface WorkOwner {
  readonly isRevoked: boolean;
}

export class WorkEntry {
  readonly work: Work;
  readonly owner: WorkOwner | undefined;

  constructor(work: Work, owner: WorkOwner | undefined) {
    this.work = work;
    this.owner = owner;
  }

  get isRevoked(): boolean {
    return this.owner?.isRevoked === true;
  }
}
