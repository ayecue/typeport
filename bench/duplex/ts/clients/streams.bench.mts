import { test } from 'vitest';

import { Encryption, EncryptionName } from './encryption.mjs';
import { StreamClient } from './load/clients.mjs';
import { ClientPool } from './load/pool.mjs';
import { ServerProcess, Runtime, RUNTIME_NAMES, ServerMode } from './server/process.mjs';

const CLIENT_COUNT = 10;
const encryption = new Encryption(EncryptionName.None);

test.for([
  { mode: ServerMode.Streams, streamWindow: 16, name: 'item by item with a window of 16' },
  { mode: ServerMode.Streams, streamWindow: undefined, name: 'item by item with the default window' },
  { mode: ServerMode.SendAll, streamWindow: 16, name: 'as a batch with a window of 16' },
  { mode: ServerMode.SendAll, streamWindow: undefined, name: 'as a batch with the default window' }
] as const)(`should stream to ${CLIENT_COUNT} clients $name`, async ({ mode, streamWindow }, { bench }) => {
  const runtimes =
    mode === ServerMode.Streams
      ? ([Runtime.Node, Runtime.Rust, Runtime.Dotnet] as const)
      : ([Runtime.Node, Runtime.Rust] as const);
  const benchmarks = await Promise.all(
    runtimes.map(async (runtime) => {
      const { port } = await ServerProcess.start(runtime, mode, encryption);
      const pool = await ClientPool.connect(port, encryption, CLIENT_COUNT, () =>
        StreamClient.connect(port, encryption, { streamWindow })
      );

      return pool.register(bench, RUNTIME_NAMES[runtime]);
    })
  );

  await bench.compare(...benchmarks, ClientPool.createOptions(CLIENT_COUNT));
});
