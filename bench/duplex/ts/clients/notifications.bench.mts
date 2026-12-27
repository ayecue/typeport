import { test } from 'vitest';

import { Encryption, EncryptionName, ENCRYPTION_NAMES } from './encryption.mjs';
import { NotificationClient } from './load/clients.mjs';
import { ClientPool } from './load/pool.mjs';
import { ServerProcess, Runtime, RUNTIME_NAMES, ServerMode } from './server/process.mjs';

test.for(
  [
    { count: 1, encryption: EncryptionName.None },
    { count: 10, encryption: EncryptionName.None },
    { count: 100, encryption: EncryptionName.None },
    { count: 500, encryption: EncryptionName.None },
    { count: 10, encryption: EncryptionName.Noise }
  ].map(({ count, encryption }) => ({ count, encryption, name: ENCRYPTION_NAMES[encryption] }))
)('should notify $count clients with encryption $name', async ({ count, encryption: name }, { bench }) => {
  const encryption = new Encryption(name);
  const benchmarks = await Promise.all(
    ([Runtime.Node, Runtime.Rust, Runtime.Dotnet] as const).map(async (runtime) => {
      const { port } = await ServerProcess.start(runtime, ServerMode.Notifications, encryption);
      const pool = await ClientPool.connect(port, encryption, count, NotificationClient.connect);

      return pool.register(bench, RUNTIME_NAMES[runtime]);
    })
  );

  await bench.compare(...benchmarks, ClientPool.createOptions(count));
});
