import { do_not_optimize } from 'mitata';

import type { IncomingStream, ResponseWriter } from '../../src/index.js';
import * as client from '../../test/calculator.client.generated.js';
import { Phase } from '../../test/calculator.provider.generated.js';
import * as provider from '../../test/calculator.provider.generated.js';
import type { BenchCase, BenchGroup } from '../case.js';
import { createConnectedPair, createPairWithOptions } from '../support/link.js';

const ITEMS = 256;

class Streamer extends provider.CalculatorRouter {
  override async handleCount(message: provider.Count, stream: ResponseWriter<Phase, number>): Promise<bigint> {
    stream.start(Phase.Active);
    for (let number = 1; number <= message.to; number++) await stream.send(number);

    return BigInt(message.to);
  }

  override async handleSum(_message: provider.Sum, terms: IncomingStream<void, bigint>): Promise<bigint> {
    let sum = 0n;

    for await (const term of terms) sum += term;

    return sum;
  }
}

class BatchStreamer extends Streamer {
  readonly #items = Array.from({ length: ITEMS }, (_, index) => index + 1);

  override async handleCount(message: provider.Count, stream: ResponseWriter<Phase, number>): Promise<bigint> {
    stream.start(Phase.Active);
    await stream.sendAll(this.#items);

    return BigInt(message.to);
  }
}

function createStreamedResponseCase(name: string, router: Streamer, streamWindow?: number): BenchCase {
  return {
    name,
    async createIteration() {
      const { user } = await createPairWithOptions({ healthCheck: false, streamWindow }, router);
      const count = new client.Count({ to: ITEMS });

      return async () => {
        let total = 0;

        for await (const number of user.send(count)) total += number;
        do_not_optimize(total);
      };
    }
  };
}

export const streams: BenchGroup = {
  name: `a stream of ${ITEMS} items`,
  cases: [
    createStreamedResponseCase('streamed response', new Streamer()),
    createStreamedResponseCase('response using sendAll', new BatchStreamer()),
    createStreamedResponseCase('response using sendAll with a one-item window', new BatchStreamer(), 1),
    {
      name: 'message stream',
      async createIteration() {
        const { user } = await createConnectedPair(new Streamer());
        const sum = new client.Sum();

        return async () => {
          const { stream, response } = user.send(sum);

          for (let term = 0n; term < BigInt(ITEMS); term++) await stream.send(term);
          await stream.end(undefined);
          do_not_optimize(await response);
        };
      }
    }
  ]
};
