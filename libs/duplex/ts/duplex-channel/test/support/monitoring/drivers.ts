import { Driver, type Receiver, Submission } from '@typeport/duplex-transport';
import { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';

export class ReportingDriver extends MemoryDriver {
  override get reportsSubmissionFailures(): boolean {
    return true;
  }
}

export class UntrackedDriver extends Driver {
  readonly transport = 'untracked';
  readonly sent: Uint8Array[] = [];
  #receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.#receiver = receiver;

    return () => {
      this.#receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    this.sent.push(batch);

    return Submission.UNTRACKED;
  }

  disconnect(): void {
    this.#receiver?.handleDisconnect();
  }
}
