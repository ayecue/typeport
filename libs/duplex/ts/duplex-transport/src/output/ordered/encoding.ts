import { BinaryWriter } from '@typeport/typecast-binary';
import { CORE } from '@typeport/duplex-core';

import { BatchWriter } from '../../frame/batch/writer.js';
import { OutboundAliasTable } from './aliases.js';
import type { Outbox } from './outbox.js';
import type { PlannedSlice, Run } from './slice.js';

/** Writes the selected ranges of the outboxes as a batch. */
export class BatchEncoding {
  readonly aliases = new OutboundAliasTable();
  readonly #writer = new BinaryWriter();

  encodeSlices(slices: readonly PlannedSlice[]): Uint8Array {
    const batch = new BatchWriter(this.#writer, CORE.major, slices.length);

    for (let index = 0; index < slices.length; index++) {
      const slice = slices[index]!;
      const key = this.aliases.assignKey(slice.route);
      const bytes = slice.outbox.frames.getBytes();

      if (slice.fragment === undefined) batch.writeSlice(key, bytes, slice.start, slice.end, slice.lastFrameStart);
      else batch.writeFragment(key, bytes, slice.fragment.contentStart, slice.end, slice.fragment.endsMessage);
    }

    return batch.finish();
  }

  encodeRun(outbox: Outbox, run: Run): Uint8Array {
    const batch = new BatchWriter(this.#writer, CORE.major, 1);
    const key = this.aliases.assignKey(run.route);

    batch.writeSlice(key, outbox.frames.getBytes(), outbox.unsentStart, run.end, run.lastFrameStart);

    return batch.finish();
  }

  clear(): void {
    this.aliases.clear();
  }
}
