import type { Receiver } from '@typeport/duplex-transport';
import { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';

/** Runs test code at the points where a driver can call back into its transport. */
export class ReentrantDriver extends MemoryDriver {
  openCount = 0;
  closeCount = 0;
  handleOpen: ((receiver: Receiver) => void) | undefined;
  handleClose: (() => void) | undefined;

  override open(receiver: Receiver): () => void {
    const close = super.open(receiver);

    this.openCount++;
    this.handleOpen?.(receiver);

    return () => {
      this.closeCount++;
      this.handleClose?.();
      close();
    };
  }

  get subscriptionCount(): number {
    return this.openCount - this.closeCount;
  }
}

export class IdleDriver extends ReentrantDriver {
  readonly idleStates: boolean[] = [];
  handleIdle: ((idle: boolean) => void) | undefined;

  setIdle(idle: boolean): void {
    this.idleStates.push(idle);
    this.handleIdle?.(idle);
  }
}
