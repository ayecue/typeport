import { once } from 'node:events';
import { setTimeout as delay } from 'node:timers/promises';
import { Bench } from 'tinybench';
import { Role } from '@typeport/duplex-core';

import {
  Count,
  Phase,
  UserChannel,
  UserRouter,
  type Progress,
  Log as ClientLog
} from '../../test/calculator.client.generated.js';
import { CalculatorChannel, CalculatorRouter, Confirm, type Log } from '../../test/calculator.provider.generated.js';
import { connectSocket, prepareClientTransport } from './encryption.js';
import { getLatencies } from '../support/latency.js';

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

class LogRouter extends CalculatorRouter {
  receivedCount = 0;

  override handleLog(message: Log): void {
    if (message.text.length !== 3 << 20) throw new Error('incomplete log');
    this.receivedCount++;
  }
}

async function reconnect(): Promise<void> {
  const socket = await connectSocket(port);

  try {
    const owner = prepareClientTransport(socket, Role.Provider);
    const channel = new CalculatorChannel(owner.transport, options);

    owner.start();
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
  const isClient = workload === 'notifications' || workload === 'stream' || workload === 'slow';
  const { transport, start } = prepareClientTransport(socket, isClient ? Role.Client : Role.Provider);
  const close = async () => {
    socket.destroy();
  };

  if (workload === 'notifications') {
    const user = new UserChannel(transport, options);
    const reader = new ProgressReader(user);

    user.use(reader);
    start();
    await reader.run();

    return { run: () => reader.run(), close };
  }

  if (workload === 'stream' || workload === 'slow') {
    const user = new UserChannel(transport, { ...options, streamWindow });

    start();

    return { run: () => readStream(user), close };
  }

  const channel = new CalculatorChannel(transport, options);
  const large = workload === 'large' || paced;
  const pair = workload === 'paced-utf8' ? 'é' : 'xx';
  const request = large ? new Confirm({ question: `${pair.repeat((2 << 20) - 1)}x?` }) : small;
  const run = async () => {
    if (!(await channel.send(request))) throw new Error('incomplete request');
  };

  start();
  await run();
  if (workload !== 'paused') return { run, close };

  const logs = new LogRouter();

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

export interface Measurement {
  samples: Float64Array;
  completed: number;
}

function createTask(client: Client, duration: number) {
  const bench = new Bench({
    concurrency: 'task',
    threshold: inFlight,
    iterations: 0,
    warmupIterations: 0,
    warmupTime: 1000,
    time: duration,
    retainSamples: true,
    throws: true
  });
  let start = performance.now();
  let completed = 0;

  bench.add(workload, client.run, {
    async: true,
    afterEach(mode) {
      const elapsed = performance.now() - start;

      if (mode === 'run' && elapsed <= duration) completed++;
      // Skip missed slots so a stall never creates a burst.
      if (paced) return delay(40 - (elapsed % 40));
      if (workload === 'churn') return delay(10);
    }
  });

  const task = bench.tasks[0]!;

  return {
    warmup: () => task.warmup(),
    async measure(begin: number): Promise<Measurement> {
      start = begin;

      return { samples: getLatencies(await task.run()), completed };
    }
  };
}

const connections: Client[] = [];

// The OS listen backlog limits the number of simultaneous handshakes.
for (let index = 0; index < clients; index += 16) {
  connections.push(...(await Promise.all(Array.from({ length: Math.min(16, clients - index) }, createClient))));
}

const duration = Number(process.argv[7]);
const tasks = workload === 'paused' ? [] : connections.map((client) => createTask(client, duration));

await Promise.all(tasks.map((task) => task.warmup()));

const start = once(process, 'message');

process.send!('ready');

const [scheduled] = (await start) as [number];
const begin = scheduled - performance.timeOrigin;

await delay(begin - performance.now());

const results = await Promise.all(tasks.map((task) => task.measure(begin)));

if (workload === 'paused') await once(process, 'message');
await Promise.all(connections.map((client) => client.close()));
process.send!(results, (error: Error | null) => {
  if (error) throw error;
  process.disconnect();
});
