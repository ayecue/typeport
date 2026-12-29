import { Bundle } from '@typeport/duplex-transport';
import { test } from 'vitest';

import { client, provider } from '../support/calculator.mjs';
import { createConnectedPair } from '../support/link.mjs';
import { Adder } from '../support/routers.mjs';

class AsyncAdder extends provider.CalculatorRouter {
  override async handleAdd(message: provider.Add): Promise<bigint> {
    return message.a + message.b;
  }
}

const ADD = new client.Add({ a: 1n, b: 2n });

function verifySum(sum: bigint): void {
  if (sum !== 3n) throw new Error('incorrect sum');
}

test('should respond to a request', async ({ bench }) => {
  const { user } = await createConnectedPair(new Adder());
  const { user: asyncUser } = await createConnectedPair(new AsyncAdder());

  await bench.compare(
    bench('synchronous handler', async () => verifySum(await user.send(ADD))),
    bench('asynchronous handler', async () => verifySum(await asyncUser.send(ADD)))
  );
});

test.for([128, 1024, 8192])('should respond to %i concurrent requests', async (count, { bench }) => {
  const { user } = await createConnectedPair(new Adder());

  await bench('requests', async () => {
    const responses = await Promise.all(Array.from({ length: count }, () => user.send(ADD)));

    responses.forEach(verifySum);
  }).run();
});

test('should respond to 1024 concurrent requests in separate bundles', async ({ bench }) => {
  const { user } = await createConnectedPair(new Adder());

  await bench('requests', async () => {
    const responses = await Promise.all(
      Array.from({ length: 1024 }, (_, index) => user.send(ADD, { bundle: Bundle.createWithKey(index + 1) }))
    );

    responses.forEach(verifySum);
  }).run();
});
