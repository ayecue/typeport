import { ErrorCode } from '@typeport/duplex-core';
import { FailureCategory, Submission } from '@typeport/duplex-transport';

import type { NativeWebSocket } from './socket.js';

export class NativeSender {
  readonly #socket: NativeWebSocket;
  #completion: ((error?: Error) => void) | undefined;

  constructor(socket: NativeWebSocket) {
    this.#socket = socket;
  }

  submit(batch: Uint8Array<ArrayBuffer>, complete: (error?: Error) => void): Submission {
    if (this.#completion) return Submission.fail(ErrorCode.Overload);

    let inline = true;
    let result: Submission = Submission.PENDING;

    const finish = (error?: Error) => {
      if (this.#completion !== finish) return;
      this.#completion = undefined;
      if (inline)
        result = error ? Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write) : Submission.COMPLETE;
      else complete(error);
    };

    this.#completion = finish;
    try {
      this.#socket.send(batch, finish);
    } catch (error) {
      this.cancel();
      throw error;
    } finally {
      inline = false;
    }

    return result;
  }

  cancel(): void {
    this.#completion = undefined;
  }
}
