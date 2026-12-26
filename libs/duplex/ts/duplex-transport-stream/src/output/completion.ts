import { ErrorCode } from '@typeport/duplex-core';
import { Submission } from '@typeport/duplex-transport';

export class RecordCompletion {
  #inline = true;
  #accepted = false;
  #outcome: Submission | undefined;

  constructor(private readonly settle: (inline: boolean, failed: boolean) => void) {}

  readonly complete = (error?: Error | null): void => {
    if (this.#outcome !== undefined) return;
    this.#outcome = error ? Submission.fail(ErrorCode.ConnectionLoss, 'write') : Submission.COMPLETE;
    this.settle(this.#inline, !!error);
  };

  markAccepted(): void {
    this.#accepted = true;
  }

  fail(): Submission {
    const failure = Submission.fail(ErrorCode.ConnectionLoss, 'write');

    // A throwing uncork can leave the accepted write outstanding. Its callback
    // still releases the lease but must never complete the failed submission.
    if (this.#accepted || this.#outcome !== undefined) return failure;
    this.#outcome = failure;
    this.settle(true, true);

    return failure;
  }

  finish(): Submission {
    this.#inline = false;

    return this.#outcome ?? Submission.PENDING;
  }
}
