import { once } from 'node:events';
import { createConnection, createServer, type Socket } from 'node:net';

import { StreamDriver } from '../../duplex-driver-stream/src/index.js';
import { UserChannel } from '../test/calculator.client.generated.js';
import { CalculatorChannel, Confirm } from '../test/calculator.provider.generated.js';
import { Confirmer, createConfirm } from './cases/egress.js';

// Each sample covers a complete exchange on an established loopback connection.
// In a burst, also time the first small reply independently of the large one.
async function measure(name: string, requests: Confirm[], iterations: number, smallIndex?: number): Promise<void> {
  const server = createServer();

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');

  const address = server.address();

  if (!address || typeof address === 'string') throw new Error('expected a TCP address');

  const connected = once(server, 'connection');
  const sender = createConnection(address.port, '127.0.0.1');
  const [receiver] = (await connected) as [Socket];

  try {
    const calculator = new CalculatorChannel(StreamDriver.createFromTcp(sender), { healthCheck: false });
    const user = new UserChannel(StreamDriver.createFromTcp(receiver), { healthCheck: false });

    user.use(new Confirmer());
    await new Promise<void>((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('no handshake acknowledgement')), 3000);

      user.subscribeAck(() => {
        clearTimeout(timeout);
        resolve();
      });
    });

    const submissionDurations: number[] = [];
    const firstSmallReplyDurations: number[] = [];
    const completionDurations: number[] = [];
    const send = (request: Confirm) => calculator.send(request);

    for (let index = -Math.floor(iterations / 4); index < iterations; index++) {
      const start = performance.now();
      const replies = requests.map(send);
      const submitted = performance.now();
      const first = smallIndex === undefined ? undefined : replies[smallIndex]!.then(() => performance.now());

      if (!(await Promise.all(replies)).every(Boolean)) throw new Error('incomplete request');
      if (index < 0) continue;
      completionDurations.push(performance.now() - start);
      submissionDurations.push(submitted - start);
      if (first === undefined) continue;
      firstSmallReplyDurations.push((await first) - start);
    }

    const formatSummary = (sample: number[]) => {
      sample.sort((a, b) => a - b);

      return [0.5, 0.95].map((p) => (sample[Math.floor(p * sample.length)]! * 1000).toFixed(2)).join('/');
    };

    console.log(
      name,
      formatSummary(submissionDurations),
      formatSummary(completionDurations),
      firstSmallReplyDurations.length ? formatSummary(firstSmallReplyDurations) : '-'
    );
  } finally {
    sender.destroy();
    receiver.destroy();
    server.close();
  }
}

console.log('case, submit, complete, first small reply (median/p95 in µs)');
await measure('32 B', [createConfirm(32)], 1000);
await measure('64 KiB', [createConfirm(64 * 1024)], 1000);
await measure('256 KiB', [createConfirm(256 * 1024)], 400);
await measure('4 MiB', [createConfirm(4096 * 1024)], 180);
await measure('256 KiB UTF-8', [new Confirm({ question: `${'界'.repeat((256 * 1024 - 1) / 3)}?` })], 450);

const small = Array<Confirm>(128).fill(createConfirm(32));
const large = createConfirm(1024 * 1024);

await measure('128 small', small, 600, 0);
await measure('1 MiB first', [large, ...small], 250, 1);
await measure('1 MiB last', [...small, large], 250, 0);
