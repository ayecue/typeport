export interface PendingUpdate {
  readonly handle: symbol;
  readonly bytes: number;
  readonly eligible: boolean;
}

export interface Update {
  readonly key: number;
  readonly bytes: number;
  readonly now: number;
  readonly interval: number | undefined;
  readonly maxAge: number;
  readonly deadline: number;
  readonly previous: PendingUpdate | undefined;
}

export type Proposal =
  | { readonly kind: 'insert'; readonly deadline: number; readonly expires: number }
  | { readonly kind: 'replace'; readonly handle: symbol; readonly expires: number }
  | { readonly kind: 'refuse' };

export type StorableProposal = Exclude<Proposal, { readonly kind: 'refuse' }>;

export type DeliveryPolicy = (update: Update) => Proposal;

/** The default policy: a pending key keeps its position and deadline and takes the newest value. */
const SnapshotPolicy = {
  propose(this: void, { now, maxAge, interval, deadline, previous }: Update): Proposal {
    const expires = now + maxAge;

    if (previous) return { kind: 'replace', handle: previous.handle, expires };

    return {
      kind: 'insert',
      deadline: interval === undefined ? deadline : Math.min(deadline, now + interval),
      expires
    };
  }
};

export const snapshot: DeliveryPolicy = SnapshotPolicy.propose;
