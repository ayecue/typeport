import type { IncomingStream, ResponseWriter } from '@typeport/duplex-channel';
import { test } from 'vitest';

import { client, provider } from '../support/calculator.mjs';
import { createConnectedPair, createPairWithOptions } from '../support/link.mjs';

const ITEM_COUNT = 256;
const RESPONSE_SUM = (ITEM_COUNT * (ITEM_COUNT + 1)) / 2;

class Streamer extends provider.CalculatorRouter {
  override async handleCount(message: provider.Count, stream: ResponseWriter<provider.Phase, number>): Promise<bigint> {
    stream.start(provider.Phase.Active);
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
  readonly #items = Array.from({ length: ITEM_COUNT }, (_, index) => index + 1);

  override async handleCount(message: provider.Count, stream: ResponseWriter<provider.Phase, number>): Promise<bigint> {
    stream.start(provider.Phase.Active);
    await stream.sendAll(this.#items);

    return BigInt(message.to);
  }
}

async function createReader(router: Streamer, streamWindow?: number): Promise<() => Promise<void>> {
  const { user } = await createPairWithOptions({ healthCheck: false, streamWindow }, router);
  const count = new client.Count({ to: ITEM_COUNT });

  return async () => {
    let sum = 0;

    for await (const number of user.send(count)) sum += number;
    if (sum !== RESPONSE_SUM) throw new Error('incomplete stream');
  };
}

test(`should stream a response of ${ITEM_COUNT} items`, async ({ bench }) => {
  const readItems = await createReader(new Streamer());
  const readBatch = await createReader(new BatchStreamer());
  const readSingleItemWindow = await createReader(new BatchStreamer(), 1);

  await bench.compare(
    bench('send', async () => readItems()),
    bench('sendAll', async () => readBatch()),
    bench('sendAll with a window of one item', async () => readSingleItemWindow())
  );
});

test(`should stream a request of ${ITEM_COUNT} items`, async ({ bench }) => {
  const { user } = await createConnectedPair(new Streamer());
  const request = new client.Sum();

  await bench('send', async () => {
    const { stream, response } = user.send(request);

    for (let term = 1n; term <= BigInt(ITEM_COUNT); term++) await stream.send(term);
    await stream.end(undefined);
    if ((await response) !== BigInt(RESPONSE_SUM)) throw new Error('incomplete stream');
  }).run();
});
