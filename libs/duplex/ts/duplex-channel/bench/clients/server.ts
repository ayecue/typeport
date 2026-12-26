import cluster from 'node:cluster';

import { clientStreamAttachment } from '@typeport/duplex-client-driver-stream';
import { providerStreamAttachment } from '@typeport/duplex-provider-driver-stream';
import { StreamDriver } from '@typeport/duplex-transport-stream';
import type { ResponseWriter } from '../../src/index.js';
import { type Confirm, Log, UserChannel, UserRouter } from '../../test/calculator.client.generated.js';
import {
  CalculatorChannel,
  CalculatorRouter,
  type Count,
  Phase,
  Progress
} from '../../test/calculator.provider.generated.js';
import { createSocketServer, prepareServerTransport } from './encryption.js';

class QuestionRouter extends UserRouter {
  constructor(
    private readonly user: UserChannel,
    private readonly driver: StreamDriver
  ) {
    super();
  }

  override handleConfirm(request: Confirm): boolean {
    if (request.question === 'pause?') {
      const log = new Log({ text: 'x'.repeat(3 << 20) });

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

class LogResponder extends CalculatorRouter {
  readonly #reply = new Progress({ phase: Phase.Active, doneShare: null, steps: [], counts: {} });

  constructor(private readonly channel: CalculatorChannel) {
    super();
  }

  override handleLog(): void {
    this.channel.send(this.#reply);
  }
}

class Counter extends CalculatorRouter {
  constructor(private readonly sendAll: boolean) {
    super();
  }

  override async handleCount(count: Count, writer: ResponseWriter<Phase, number>): Promise<bigint> {
    writer.start(Phase.Active);
    if (this.sendAll) await writer.sendAll(generateNumbers(count.to));
    else for (let index = 1; index <= count.to; index++) await writer.send(index);

    return BigInt((count.to * (count.to + 1)) / 2);
  }
}

const server = createSocketServer((socket) => {
  const servesCalculator = ['notifications', 'streams', 'send-all'].includes(process.argv[2]!);
  const driver = StreamDriver.createFromTcp(socket, [
    servesCalculator ? providerStreamAttachment : clientStreamAttachment
  ]);
  const { transport, start } = prepareServerTransport(driver);

  if (process.argv[2] === 'notifications') {
    const channel = new CalculatorChannel(transport, { healthCheck: false });

    channel.use(new LogResponder(channel));
  } else if (process.argv[2] === 'streams' || process.argv[2] === 'send-all') {
    new CalculatorChannel(transport, { healthCheck: false }).use(new Counter(process.argv[2] === 'send-all'));
  } else {
    const user = new UserChannel(transport, { healthCheck: false });

    user.use(new QuestionRouter(user, driver));
  }

  start();
});

const workers = Number(process.env.SERVER_WORKERS ?? 1);

if (workers > 1 && cluster.isPrimary) {
  // Node distributes accepted sockets. The same worker owns each connection
  // from its handshake through its last write, including all decoding.
  const pids: number[] = [];

  cluster.on('exit', () => process.exit(1));
  cluster.on('listening', (worker, address) => {
    pids.push(worker.process.pid!);
    if (pids.length !== workers) return;
    console.log('port', address.port, ...pids);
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
