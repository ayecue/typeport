import { Driver, Submission, type Receiver } from '@typeport/duplex-transport';

import { ServiceRouter } from '@typeport/duplex-test-support/fixtures/login.provider';
import { type Ask, ProviderRouter } from '@typeport/duplex-test-support/fixtures/peers.provider';

export { encodeOpen, encodeClose, encodeWhoamiRequest } from './frames.js';

export class LoopbackDriver extends Driver {
  readonly transport = 'memory';
  readonly sent: Uint8Array[] = [];
  receiver: Receiver | undefined;

  open(receiver: Receiver): () => void {
    this.receiver = receiver;

    return () => {
      this.receiver = undefined;
    };
  }

  submit(batch: Uint8Array): Submission {
    this.sent.push(batch.slice());

    return Submission.UNTRACKED;
  }
}

export class EchoProviderRouter extends ProviderRouter {
  override handleAsk(message: Ask): string {
    return `reply:${message.text}`;
  }
}

export class WhoamiRouter extends ServiceRouter {
  constructor(readonly identity: string) {
    super();
  }

  override handleWhoami(): string {
    return this.identity;
  }
}

export async function settle(): Promise<void> {
  for (let round = 0; round < 6; round++) await new Promise((resolve) => setTimeout(resolve, 0));
}
