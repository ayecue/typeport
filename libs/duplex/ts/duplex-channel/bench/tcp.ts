import { once } from 'node:events';
import { createConnection, createServer, type Socket } from 'node:net';
import { Bench } from 'tinybench';

import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { ProviderStreamDriver } from '@typeport/duplex-provider-driver-stream';
import { UserChannel } from '../test/calculator.client.generated.js';
import { CalculatorChannel, Confirm } from '../test/calculator.provider.generated.js';
import { Confirmer, createConfirm } from './cases/egress.js';
import { getLatencies, recordLatencies } from './support/latency.js';

// Each sample covers a complete exchange on an established loopback connection.
// In a burst, also time the first small reply independently of the large one.
async function measure(name: string, requests: Confirm[], iterations: number, smallIndex?: number): Promise<void> {
  const server = createServer();

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');

  const address = server.address();

  if (!address || typeof address === 'string') throw new Error('expected a TCP address');

  const connection = once(server, 'connection');
  const sender = createConnection(address.port, '127.0.0.1');
  const [receiver] = (await connection) as [Socket];

  try {
    const service = ProviderStreamDriver.adoptTcp(sender);
    const client = ClientStreamDriver.adoptTcp(receiver);
    const calculator = new CalculatorChannel(service.transport, { healthCheck: false });
    const user = new UserChannel(client.transport, {
      healthCheck: false,
      routers: [new Confirmer()]
    });

    await new Promise<void>((resolve, reject) => {
      const timeout = setTimeout(() => reject(new Error('no handshake acknowledgement')), 3000);

      user.subscribeAck(() => {
        clearTimeout(timeout);
        resolve();
      });
      service.start();
      client.start();
    });

    const bench = new Bench({
      iterations,
      warmupIterations: Math.floor(iterations / 4),
      time: 0,
      warmupTime: 0,
      retainSamples: true,
      throws: true
    });
    const send = (request: Confirm) => calculator.send(request);
    let replies: Promise<boolean>[];
    const submit = () => {
      replies = requests.map(send);
    };

    const complete = async () => {
      if (!(await Promise.all(replies)).every(Boolean)) throw new Error('incomplete request');
    };

    bench.add('submit', submit, { async: false, afterEach: complete });
    bench.add('complete', async () => {
      submit();
      await complete();
    });
    if (smallIndex !== undefined) {
      bench.add(
        'first small reply',
        async () => {
          submit();
          await replies[smallIndex];
        },
        { afterEach: complete }
      );
    }

    const tasks = await bench.run();
    const times = tasks.map((task) => {
      const { p50, p95 } = recordLatencies(getLatencies(task));

      return `${Number((p50 * 1000).toPrecision(4))}/${Number((p95 * 1000).toPrecision(4))}`;
    });

    console.log(name, times[0], times[1], times[2] ?? '-');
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
