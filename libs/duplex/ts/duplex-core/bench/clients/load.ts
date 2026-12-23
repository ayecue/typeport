import { once } from 'node:events';
import { setTimeout as delay } from 'node:timers/promises';

import {
  Count,
  Phase,
  UserChannel,
  UserRouter,
  type Progress,
  Log as ClientLog
} from '../../test/calculator.client.generated.js';
import { CalculatorChannel, CalculatorRouter, Confirm, type Log } from '../../test/calculator.provider.generated.js';
import { connectSocket, createClientTransport } from './encryption.js';

export type Workload =
  'small' | 'large' | 'paced' | 'paced-utf8' | 'paused' | 'churn' | 'stream' | 'slow' | 'notifications';

const port = Number(process.argv[2]);
const workload = process.argv[3] as Workload;
const clients = Number(process.argv[4]);
const streamWindow = process.argv[5] === 'default' ? undefined : Number(process.argv[5]);
const inFlight = workload === 'small' ? Number(process.argv[6]) : 1;
const paced = workload === 'paced' || workload === 'paced-utf8';
const options = { healthCheck: false } as const;
const small = new Confirm({ question: `${'x'.repeat(31)}?` });
const count = new Count({ to: 256 });

class ProgressReader extends UserRouter {
  readonly #log = new ClientLog({ text: 'a short log line' });
  #resolve: (() => void) | undefined;

  constructor(private readonly user: UserChannel) {
    super();
  }

  run(): Promise<void> {
    return new Promise((resolve) => {
      this.#resolve = resolve;
      this.user.send(this.#log);
    });
  }

  override handleProgress(reply: Progress): void {
    if (reply.phase !== Phase.Active || this.#resolve === undefined) throw new Error('unexpected Progress');
    this.#resolve();
    this.#resolve = undefined;
  }
}

class Logs extends CalculatorRouter {
  receivedCount = 0;

  override handleLog(message: Log): void {
    if (message.text.length !== 3 << 20) throw new Error('incomplete log');
    this.receivedCount++;
  }
}

async function reconnect(): Promise<void> {
  const socket = await connectSocket(port);

  try {
    const channel = new CalculatorChannel(createClientTransport(socket), options);

    if (!(await channel.send(small))) throw new Error('incomplete request after connecting');
  } finally {
    socket.destroy();
  }
}

async function readStream(channel: UserChannel): Promise<void> {
  const response = channel.send(count);
  let items = 0;

  if ((await response.start()) !== Phase.Active) throw new Error('unexpected stream start');
  for await (const item of response) {
    if (item !== ++items) throw new Error('unexpected stream item');
    if (workload !== 'slow' || items % 16 !== 0 || items === count.to) continue;
    await delay(5);
  }

  if (items !== count.to || (await response.end()) !== BigInt((items * (items + 1)) / 2))
    throw new Error('incomplete stream');
}

interface Client {
  run(): Promise<void>;
  close(): Promise<void>;
}

async function createClient(): Promise<Client> {
  if (workload === 'churn') return { run: reconnect, close: async () => {} };

  const socket = await connectSocket(port);
  const transport = createClientTransport(socket);
  const close = async () => {
    socket.destroy();
  };

  if (workload === 'notifications') {
    const user = new UserChannel(transport, options);
    const reader = new ProgressReader(user);

    user.use(reader);
    await reader.run();

    return { run: () => reader.run(), close };
  }

  if (workload === 'stream' || workload === 'slow') {
    const user = new UserChannel(transport, { ...options, streamWindow });

    return { run: () => readStream(user), close };
  }

  const channel = new CalculatorChannel(transport, options);
  const large = workload === 'large' || paced;
  const pair = workload === 'paced-utf8' ? 'é' : 'xx';
  const request = large ? new Confirm({ question: `${pair.repeat((2 << 20) - 1)}x?` }) : small;
  const run = async () => {
    if (!(await channel.send(request))) throw new Error('incomplete request');
  };

  await run();
  if (workload !== 'paused') return { run, close };

  const logs = new Logs();

  channel.use(logs);
  socket.pause();

  const reply = channel.send(new Confirm({ question: 'pause?' }));

  return {
    run: async () => {},
    async close() {
      socket.resume();
      if (!(await reply) || logs.receivedCount !== 3) throw new Error('failed to drain the stalled connection');
      await close();
    }
  };
}

async function repeat(client: Client, begin: number, end: number, samples: number[]): Promise<void> {
  let nextSend = performance.now();

  while (performance.now() < end) {
    const start = performance.now();

    await client.run();

    const finished = performance.now();

    if (finished >= begin && finished < end) samples.push(finished - start);
    if (workload === 'churn') await delay(10);
    if (!paced) continue;
    // Keep a 40 ms period between sends, skipping missed slots after a stall.
    do nextSend += 40;
    while (nextSend <= finished);
    await delay(nextSend - finished);
  }
}

async function exercise(client: Client, begin: number, end: number): Promise<Float64Array> {
  const samples: number[] = [];

  if (workload === 'paused') await delay(Math.max(0, end - performance.now()));
  else {
    // Keep one sample set per socket for the fairness calculation.
    await Promise.all(Array.from({ length: inFlight }, () => repeat(client, begin, end, samples)));
  }

  return Float64Array.from(samples);
}

const connections: Client[] = [];

// Keep simultaneous handshakes below the OS listen backlog.
for (let index = 0; index < clients; index += 16) {
  connections.push(...(await Promise.all(Array.from({ length: Math.min(16, clients - index) }, createClient))));
}

const start = once(process, 'message');

process.send!('ready');

const [schedule] = (await start) as [{ start: number; duration: number }];
const begin = schedule.start - performance.timeOrigin;
const results = await Promise.all(connections.map((client) => exercise(client, begin, begin + schedule.duration)));

await Promise.all(connections.map((client) => client.close()));
process.send!(results, (error: Error | null) => {
  if (error) throw error;
  process.disconnect();
});
