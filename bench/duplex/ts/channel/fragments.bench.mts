import { test } from 'vitest';

import type { provider } from '../support/calculator.mjs';
import { createConnectedPair } from '../support/link.mjs';
import { Confirmer, createConfirm } from '../support/routers.mjs';

const KIBIBYTE = 1024;

async function createSender(requests: readonly provider.Confirm[]): Promise<() => Promise<void>> {
  const { user, calculator } = await createConnectedPair();

  user.use(new Confirmer());

  return async () => {
    const responses = await Promise.all(requests.map((request) => calculator.send(request)));

    if (!responses.every(Boolean)) throw new Error('incomplete request');
  };
}

// A 64 KiB question plus its frame header needs a second batch.
test.for([1, 4, 32, 63, 64, 65, 256, 4095, 4096, 4097])(
  'should respond to a request of %d KiB',
  async (size, { bench }) => {
    const send = await createSender([createConfirm(size * KIBIBYTE)]);

    await bench('request', async () => send()).run();
  }
);

test('should respond to a multibyte request of 256 KiB', async ({ bench }) => {
  const send = await createSender([createConfirm(256 * KIBIBYTE, '界')]);

  await bench('request', async () => send()).run();
});

test('should respond to 128 small requests beside a request of 1 MiB', async ({ bench }) => {
  const small = Array<provider.Confirm>(128).fill(createConfirm(32));
  const large = createConfirm(KIBIBYTE * KIBIBYTE);
  const sendSmall = await createSender(small);
  const sendLargeFirst = await createSender([large, ...small]);
  const sendLargeLast = await createSender([...small, large]);

  await bench.compare(
    bench('small requests only', async () => sendSmall()),
    bench('large request first', async () => sendLargeFirst()),
    bench('large request last', async () => sendLargeLast())
  );
});
