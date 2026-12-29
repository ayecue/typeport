export interface SlotOptions {
  readonly maxSlots?: number;
  readonly maxOwners?: number;
  readonly clock?: () => number;
}
