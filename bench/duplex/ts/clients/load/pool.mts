import { onTestFinished, type Bench, type BenchFnOptions, type BenchRunOptions } from 'vitest';

import type { Encryption } from '../encryption.mjs';
import type { Client, CreateClient } from './clients.mjs';

export const RUN_TIME = 3000;
export const WARMUP_TIME = 1000;

// The backlog of a listening socket limits the number of simultaneous handshakes.
const HANDSHAKE_COUNT = 16;

interface Participant {
  readonly client: Client;
  count: number;
}

export class ClientPool {
  readonly #clients: Participant[];
  readonly #idleClients: Participant[];

  private constructor(clients: readonly Client[], requestsPerClient: number) {
    this.#clients = clients.map((client) => ({ client, count: 0 }));
    this.#idleClients = Array.from({ length: requestsPerClient }, () => this.#clients).flat();
  }

  static async connect(
    port: number,
    encryption: Encryption,
    count: number,
    connect: CreateClient,
    requestsPerClient = 1
  ): Promise<ClientPool> {
    const clients: Client[] = [];

    onTestFinished(async () => {
      await Promise.all(clients.map((client) => client.close()));
    });

    while (clients.length < count) {
      const size = Math.min(HANDSHAKE_COUNT, count - clients.length);

      const attempts = await Promise.allSettled(Array.from({ length: size }, () => connect(port, encryption)));

      for (const result of attempts) if (result.status === 'fulfilled') clients.push(result.value);

      const failure = attempts.find((result) => result.status === 'rejected');

      if (failure) throw failure.reason;
    }

    return new ClientPool(clients, requestsPerClient);
  }

  /** An iteration limit would cap the number of simultaneous exchanges. */
  static createOptions(concurrentRequests: number): BenchRunOptions {
    return {
      concurrency: 'task',
      threshold: concurrentRequests,
      iterations: 0,
      time: RUN_TIME,
      warmupIterations: 0,
      warmupTime: WARMUP_TIME
    };
  }

  register(bench: Bench, name: string, hooks: Pick<BenchFnOptions, 'beforeAll' | 'afterAll'> = {}) {
    const clients = this.#clients;
    let start: number;

    return bench(
      name,
      {
        async beforeAll(mode) {
          await hooks.beforeAll?.call(this, mode);
          for (const entry of clients) entry.count = 0;
          start = performance.now();
        },
        async afterAll(mode) {
          const elapsed = performance.now() - start;

          await hooks.afterAll?.call(this, mode);
          if (mode !== 'run') return;

          const counts = clients.map((entry) => entry.count);
          const total = counts.reduce((sum, count) => sum + count, 0);
          const squares = counts.reduce((sum, count) => sum + count * count, 0);
          const fairness = total ** 2 / (clients.length * squares);

          console.log(
            `${name}: ${Math.round((total * 1000) / elapsed)} exchanges/s, Jain fairness ${fairness.toFixed(4)}`
          );
        }
      },
      async () => {
        const entry = this.#idleClients.pop();

        if (entry === undefined) throw new Error('every client is busy');
        await entry.client.exchange();
        entry.count++;
        this.#idleClients.push(entry);
      }
    );
  }
}
