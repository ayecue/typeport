/** Scheduling grant emitted by an ordered strategy for one route in the next batch. */
export interface OutboxGrant {
  readonly outbox: number;
  readonly bundle: number;
  readonly byteBudget: number;
  readonly fragmentSize: number;
  readonly minFragment: number;
  readonly maxFrames?: number;
}

export const OutboxGrant = {
  budget(outbox: number, bundle: number, byteBudget: number, fragmentSize: number, minFragment: number): OutboxGrant {
    return { outbox, bundle, byteBudget, fragmentSize, minFragment };
  },

  singleFrame(outbox: number, bundle: number, fragmentSize: number): OutboxGrant {
    return {
      outbox,
      bundle,
      byteBudget: fragmentSize,
      fragmentSize,
      minFragment: fragmentSize,
      maxFrames: 1
    };
  }
};
