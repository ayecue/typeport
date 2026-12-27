import { onTestFinished, test } from 'vitest';

import { createConfirm } from '../support/routers.mjs';
import { Encryption, EncryptionName, ENCRYPTION_NAMES } from './encryption.mjs';
import { ConfirmClient, type CreateClient } from './load/clients.mjs';
import { ClientPool } from './load/pool.mjs';
import { ServerProcess, Runtime, RUNTIME_NAMES, ServerMode } from './server/process.mjs';

const RUNTIMES = [Runtime.Node, Runtime.Rust, Runtime.Dotnet] as const;

const connectSmall: CreateClient = (port, encryption) => ConfirmClient.connect(port, encryption, createConfirm(32));
const connectLarge: CreateClient = (port, encryption) =>
  ConfirmClient.connect(port, encryption, createConfirm(4 << 20));

function createEncryption(name: EncryptionName): Encryption {
  const encryption = Encryption.create(name);

  onTestFinished(() => encryption.dispose());

  return encryption;
}

test.for([
  { clients: 1, requests: 1 },
  { clients: 10, requests: 1 },
  { clients: 50, requests: 1 },
  { clients: 100, requests: 1 },
  { clients: 500, requests: 1 },
  { clients: 100, requests: 5 },
  { clients: 50, requests: 10 },
  { clients: 10, requests: 16 }
])('should respond to $clients clients with $requests requests each', async ({ clients, requests }, { bench }) => {
  const encryption = createEncryption(EncryptionName.None);
  const benchmarks = await Promise.all(
    RUNTIMES.map(async (runtime) => {
      const { port } = await ServerProcess.start(runtime, ServerMode.Owned, encryption);
      const pool = await ClientPool.connect(port, encryption, clients, connectSmall, requests);

      return pool.register(bench, RUNTIME_NAMES[runtime]);
    })
  );

  await bench.compare(...benchmarks, ClientPool.createOptions(clients * requests));
});

test.for([EncryptionName.Noise, EncryptionName.Tls].map((name) => ({ name, label: ENCRYPTION_NAMES[name] })))(
  'should respond to 10 clients over $label',
  async ({ name }, { bench }) => {
    const encryption = createEncryption(name);
    // .NET SslStream uses Apple SecureTransport on macOS, which does not support TLS 1.3.
    const runtimes =
      name === EncryptionName.Tls && process.platform === 'darwin' ? ([Runtime.Node, Runtime.Rust] as const) : RUNTIMES;
    const benchmarks = await Promise.all(
      runtimes.map(async (runtime) => {
        const { port } = await ServerProcess.start(runtime, ServerMode.Owned, encryption);
        const pool = await ClientPool.connect(port, encryption, 10, connectSmall);

        return pool.register(bench, RUNTIME_NAMES[runtime]);
      })
    );

    await bench.compare(...benchmarks, ClientPool.createOptions(10));
  }
);

test('should respond to a request of 4 MiB', async ({ bench }) => {
  const encryption = createEncryption(EncryptionName.None);
  const servers: [name: string, runtime: Runtime, mode: ServerMode][] = [
    ['node', Runtime.Node, ServerMode.Owned],
    ['rust', Runtime.Rust, ServerMode.Owned],
    ['rust with a borrowed request', Runtime.Rust, ServerMode.Borrowed],
    ['dotnet', Runtime.Dotnet, ServerMode.Owned]
  ];
  const benchmarks = await Promise.all(
    servers.map(async ([name, runtime, mode]) => {
      const { port } = await ServerProcess.start(runtime, mode, encryption);
      const pool = await ClientPool.connect(port, encryption, 1, connectLarge);

      return pool.register(bench, name);
    })
  );

  await bench.compare(...benchmarks, ClientPool.createOptions(1));
});

test('should connect and respond to the first request', async ({ bench }) => {
  const encryption = createEncryption(EncryptionName.None);
  const benchmarks = await Promise.all(
    RUNTIMES.map(async (runtime) => {
      const { port } = await ServerProcess.start(runtime, ServerMode.Owned, encryption);

      return bench(RUNTIME_NAMES[runtime], async () => {
        const client = await connectSmall(port, encryption);

        await client.close();
      });
    })
  );

  // Every closed connection occupies a local port for a while, so a time limit could exhaust them.
  await bench.compare(...benchmarks, { iterations: 500, time: 0, warmupIterations: 50, warmupTime: 0 });
});
