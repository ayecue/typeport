import { expect, test, type BenchFnOptions } from 'vitest';

import { createConfirm } from '../support/routers.mjs';
import { Encryption, EncryptionName } from './encryption.mjs';
import { ConfirmClient, StreamClient, type CreateClient } from './load/clients.mjs';
import { ClientPool, RUN_TIME, WARMUP_TIME } from './load/pool.mjs';
import { LoadProcess, Workload, WORKLOAD_NAMES } from './load/process.mjs';
import { ServerProcess, Runtime, RUNTIME_NAMES, ServerMode } from './server/process.mjs';

const CLIENT_COUNT = 10;
const RUNTIMES = [Runtime.Node, Runtime.Rust, Runtime.Dotnet] as const;
const encryption = new Encryption(EncryptionName.None);

const connectSmall: CreateClient = (port) => ConfirmClient.connect(port, encryption, createConfirm(32));
const connectStream: CreateClient = (port) => StreamClient.connect(port, encryption, { streamWindow: 16 });

/** Runs the load only while its own server is measured, so the servers don't compete for processor time. */
function createLoadHooks(server: ServerProcess, workload: Workload, processCount = 1) {
  let loads: LoadProcess[] = [];

  return {
    async beforeAll() {
      loads = await Promise.all(
        Array.from({ length: processCount }, () => LoadProcess.start(server.port, workload, encryption))
      );
      server.queuedBytes.length = 0;
    },
    async afterAll(mode: Parameters<NonNullable<BenchFnOptions['afterAll']>>[0]) {
      const fullSamples = server.queuedBytes.filter((bytes) => bytes > 0);
      const duration = mode === 'run' ? RUN_TIME : WARMUP_TIME;

      await Promise.all(loads.map((load) => load.stop()));
      if (workload !== Workload.Paused) return;
      expect(fullSamples.length, 'samples of a full output queue').toBeGreaterThanOrEqual(duration / 500);
    }
  };
}

const workloads: [Workload, ServerMode, CreateClient][] = [
  [Workload.Paced, ServerMode.Owned, connectSmall],
  [Workload.PacedMultibyte, ServerMode.Owned, connectSmall],
  [Workload.Paused, ServerMode.Owned, connectSmall],
  [Workload.Reconnecting, ServerMode.Owned, connectSmall],
  [Workload.Slow, ServerMode.Streams, connectStream]
];

test.for(workloads.map(([workload, mode, connect]) => ({ workload, mode, connect, label: WORKLOAD_NAMES[workload] })))(
  `should respond to ${CLIENT_COUNT} clients with $label background traffic`,
  async ({ workload, mode, connect }, { bench }) => {
    const benchmarks = await Promise.all(
      RUNTIMES.map(async (runtime) => {
        const server = await ServerProcess.start(runtime, mode, encryption);
        const pool = await ClientPool.connect(server.port, encryption, CLIENT_COUNT, connect);

        return pool.register(bench, RUNTIME_NAMES[runtime], createLoadHooks(server, workload));
      })
    );

    await bench.compare(...benchmarks, ClientPool.createOptions(CLIENT_COUNT));
  }
);

test(`should respond to ${CLIENT_COUNT} clients beside large requests`, async ({ bench }) => {
  const connect = (server: ServerProcess) => ClientPool.connect(server.port, encryption, CLIENT_COUNT, connectSmall);
  const node = await ServerProcess.start(Runtime.Node, ServerMode.Owned, encryption);
  const cluster = await ServerProcess.start(Runtime.Node, ServerMode.Owned, encryption, 4);
  const smallRequestServer = await ServerProcess.start(Runtime.Node, ServerMode.Owned, encryption);
  const large = await ServerProcess.start(Runtime.Node, ServerMode.Owned, encryption);
  const rust = await ServerProcess.start(Runtime.Rust, ServerMode.Owned, encryption);
  const rustBorrowServer = await ServerProcess.start(Runtime.Rust, ServerMode.Borrowed, encryption);
  const dotnet = await ServerProcess.start(Runtime.Dotnet, ServerMode.Owned, encryption);
  const nodePool = await connect(node);
  const clusterPool = await connect(cluster);
  const isolatedPool = await connect(smallRequestServer);
  const rustPool = await connect(rust);
  const borrowedPool = await connect(rustBorrowServer);
  const dotnetPool = await connect(dotnet);

  await bench.compare(
    nodePool.register(bench, 'node', createLoadHooks(node, Workload.Large)),
    clusterPool.register(bench, 'node with 4 workers', createLoadHooks(cluster, Workload.Large)),
    isolatedPool.register(bench, 'node with a process for large requests', createLoadHooks(large, Workload.Large)),
    rustPool.register(bench, 'rust', createLoadHooks(rust, Workload.Large)),
    borrowedPool.register(bench, 'rust with borrowed requests', createLoadHooks(rustBorrowServer, Workload.Large)),
    dotnetPool.register(bench, 'dotnet', createLoadHooks(dotnet, Workload.Large)),
    ClientPool.createOptions(CLIENT_COUNT)
  );
});

// Four other processes supply load beyond the throughput of the measured clients' single thread.
test(`should respond to ${CLIENT_COUNT} clients beside 160 others`, async ({ bench }) => {
  const benchmarks = await Promise.all(
    RUNTIMES.map(async (runtime) => {
      const server = await ServerProcess.start(runtime, ServerMode.Owned, encryption);
      const pool = await ClientPool.connect(server.port, encryption, CLIENT_COUNT, connectSmall);

      return pool.register(bench, RUNTIME_NAMES[runtime], createLoadHooks(server, Workload.Busy, 4));
    })
  );

  await bench.compare(...benchmarks, ClientPool.createOptions(CLIENT_COUNT));
});
