import { ErrorCode } from '@typeport/duplex-core';
import { Submission, type RecordCapacity } from '@typeport/duplex-transport';

import { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';

export class BoundedDriver extends MemoryDriver {
  readonly capacity = { available: 0, limit: 1 << 20 };

  constructor(readonly deferCompletion: boolean) {
    super();
  }

  override get recordCapacity(): RecordCapacity {
    return this.capacity;
  }

  override get notifiesCapacity(): boolean {
    return true;
  }

  override submit(batch: Uint8Array, sequence: number): Submission {
    if (batch.byteLength > this.capacity.available) return Submission.fail(ErrorCode.Overload);

    const result = super.submit(batch, sequence);

    return this.deferCompletion ? Submission.PENDING : result;
  }
}
