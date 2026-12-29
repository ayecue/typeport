import { MAX_BUFFERED_BYTES } from '@typeport/duplex-strategy';

export interface SnapshotLimits {
  readonly keys: number;
  readonly bytes: number;
  readonly updateBytes: number;
}

export interface SnapshotOptions {
  readonly limits: SnapshotLimits;
  readonly maxAge: number;
  readonly interval?: number;
}

export const LimitChecks = {
  isPositive(value: number): boolean {
    return Number.isSafeInteger(value) && value > 0 && value <= 0x7fff_ffff;
  },

  copyValid(limits: SnapshotLimits): SnapshotLimits {
    const { keys, bytes, updateBytes } = limits;

    if (
      !LimitChecks.isPositive(keys) ||
      !LimitChecks.isPositive(bytes) ||
      !LimitChecks.isPositive(updateBytes) ||
      updateBytes > bytes ||
      bytes >= MAX_BUFFERED_BYTES
    )
      throw new RangeError('Invalid snapshot limits');

    return { keys, bytes, updateBytes };
  },

  accepts(strategyLimits: SnapshotLimits, { limits, interval, maxAge }: SnapshotOptions): boolean {
    return (
      limits.keys <= strategyLimits.keys &&
      limits.bytes <= strategyLimits.bytes &&
      limits.updateBytes <= strategyLimits.updateBytes &&
      LimitChecks.isPositive(maxAge) &&
      (interval === undefined || LimitChecks.isPositive(interval))
    );
  }
};
