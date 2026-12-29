import type { ErrorCode } from '@typeport/duplex-core';
import { Driver, Submission, type Receiver } from '@typeport/duplex-transport';

import { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

export class CapacityDriver extends MemoryDriver {
  onProbe: (() => void) | undefined;

  override getQueuedBytes(): number {
    const probe = this.onProbe;

    this.onProbe = undefined;
    probe?.();

    return super.getQueuedBytes();
  }
}

export class UntrackedMemoryDriver extends Driver {
  readonly transport = 'memory';
  readonly postedBatches: Uint8Array[] = [];
  #receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.#receiver = receiver;

    return () => {
      this.#receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    this.postedBatches.push(batch);

    return Submission.UNTRACKED;
  }

  receive(batch: Uint8Array): void {
    this.#receiver?.receive(batch);
  }

  disconnect(reason?: ErrorCode): void {
    this.#receiver?.handleDisconnect(reason);
  }
}

export function tryCreateTransport(driver: MemoryDriver): unknown {
  try {
    return startTransport(driver);
  } catch (error) {
    return error;
  }
}
