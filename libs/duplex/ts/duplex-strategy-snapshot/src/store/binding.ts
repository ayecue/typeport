import type { DeliverySubmission } from '@typeport/duplex-strategy';
import type { SnapshotOptions } from '../limits.js';
import { ProposalKind, type StorableProposal, type Update } from '../policy.js';
import type { Slot } from './slot.js';

export class Binding {
  readonly slots = new Map<number, Slot>();
  bytes = 0;
  deadline = Infinity;

  constructor(readonly options: SnapshotOptions) {}

  describe({ key, bytes, now }: DeliverySubmission, slot: Slot | undefined): Update {
    const { maxAge, interval } = this.options;

    return { key, bytes, now, maxAge, interval, deadline: this.deadline, previous: slot?.describe() };
  }

  acceptsProposal(proposal: StorableProposal, slot: Slot | undefined, now: number): boolean {
    const { expires } = proposal;
    const deadline = this.getProposedDeadline(proposal);

    if (
      slot
        ? proposal.kind !== ProposalKind.Replace || proposal.handle !== slot.handle
        : proposal.kind !== ProposalKind.Insert
    )
      return false;

    return (
      typeof expires === 'number' &&
      typeof deadline === 'number' &&
      expires > now &&
      expires <= now + this.options.maxAge &&
      deadline >= now &&
      deadline <= this.deadline
    );
  }

  getProposedDeadline(proposal: StorableProposal): number {
    return proposal.kind === ProposalKind.Insert ? proposal.deadline : this.deadline;
  }

  fitsLimits(slot: Slot | undefined, bytes: number): boolean {
    const { limits } = this.options;

    return (
      bytes <= limits.updateBytes &&
      this.bytes + bytes - (slot?.bytes ?? 0) <= limits.bytes &&
      (slot !== undefined || this.slots.size < limits.keys)
    );
  }

  markEligible(): void {
    for (const slot of this.slots.values()) slot.eligible = true;
    this.deadline = Infinity;
  }
}
