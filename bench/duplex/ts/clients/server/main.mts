import cluster from 'node:cluster';

import type { ResponseWriter } from '@typeport/duplex-channel';
import { clientStreamAttachment } from '@typeport/duplex-client-driver-stream';
import { providerStreamAttachment } from '@typeport/duplex-provider-driver-stream';
import { StreamDriver } from '@typeport/duplex-transport-stream';

import { client, provider } from '../../support/calculator.mjs';
import { Encryption } from '../encryption.mjs';

const mode = process.argv[2]!;
const encryption = Encryption.readEnvironment();

class QuestionRouter extends client.UserRouter {
  constructor(
    private readonly user: client.UserChannel,
    private readonly driver: StreamDriver
  ) {
    super();
  }

  override handleConfirm(request: client.Confirm): boolean {
    if (request.question === 'pause?') {
      const log = new client.Log({ text: 'x'.repeat(3 << 20) });

      for (let index = 0; index < 3; index++) this.user.send(log);

      const sampler = setInterval(() => {
        const queueBytes = this.driver.getQueuedBytes();

        console.log('queued', queueBytes);
        if (queueBytes !== 0 && this.user.closeReason === undefined) return;
        clearInterval(sampler);
      }, 250);
    }

    return request.question.endsWith('?');
  }
}

function* generateNumbers(to: number) {
  for (let index = 1; index <= to; index++) yield index;
}

class LogResponder extends provider.CalculatorRouter {
  readonly #progress = new provider.Progress({ phase: provider.Phase.Active, doneShare: null, steps: [], counts: {} });

  constructor(private readonly channel: provider.CalculatorChannel) {
    super();
  }

  override handleLog(): void {
    this.channel.send(this.#progress);
  }
}

class Counter extends provider.CalculatorRouter {
  constructor(private readonly sendAll: boolean) {
    super();
  }

  override async handleCount(count: provider.Count, writer: ResponseWriter<provider.Phase, number>): Promise<bigint> {
    writer.start(provider.Phase.Active);
    if (this.sendAll) await writer.sendAll(generateNumbers(count.to));
    else for (let index = 1; index <= count.to; index++) await writer.send(index);

    return BigInt((count.to * (count.to + 1)) / 2);
  }
}

const server = encryption.createSocketServer((socket) => {
  const servesCalculator = ['notifications', 'streams', 'send-all'].includes(mode);
  const driver = StreamDriver.createFromTcp(socket, [
    servesCalculator ? providerStreamAttachment : clientStreamAttachment
  ]);
  const { transport, start } = encryption.prepareServer(driver);

  if (mode === 'notifications') {
    const channel = new provider.CalculatorChannel(transport, { healthCheck: false });

    channel.use(new LogResponder(channel));
  } else if (mode === 'streams' || mode === 'send-all') {
    new provider.CalculatorChannel(transport, { healthCheck: false }).use(new Counter(mode === 'send-all'));
  } else {
    const user = new client.UserChannel(transport, { healthCheck: false });

    user.use(new QuestionRouter(user, driver));
  }

  start();
});

// A process that a signal ends writes no CPU profile.
process.once('SIGTERM', () => process.exit());

const workers = Number(process.env.SERVER_WORKERS ?? 1);

if (workers > 1 && cluster.isPrimary) {
  // Node distributes accepted sockets. The same worker owns each connection
  // from its handshake through its last write, including all decoding.
  let clientCount = 0;

  cluster.on('exit', () => process.exit(1));
  cluster.on('listening', (_, address) => {
    if (++clientCount !== workers) return;
    console.log('port', address.port);
  });
  for (let index = 0; index < workers; index++) cluster.fork();
} else {
  server.listen(0, '127.0.0.1', () => {
    if (cluster.isWorker) return;

    const address = server.address();

    if (!address || typeof address === 'string') throw new Error('expected a TCP address');
    console.log('port', address.port);
  });
}
