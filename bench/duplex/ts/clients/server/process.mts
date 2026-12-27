import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

import { waitForStartup } from '../child.mjs';
import type { Encryption } from '../encryption.mjs';

export enum Runtime {
  Node,
  Rust,
  Dotnet
}

export const RUNTIME_NAMES = { [Runtime.Node]: 'node', [Runtime.Rust]: 'rust', [Runtime.Dotnet]: 'dotnet' };

export enum ServerMode {
  Owned,
  Borrowed,
  Streams,
  SendAll,
  Notifications
}

const MODES = {
  [ServerMode.Owned]: 'owned',
  [ServerMode.Borrowed]: 'borrowed',
  [ServerMode.Streams]: 'streams',
  [ServerMode.SendAll]: 'send-all',
  [ServerMode.Notifications]: 'notifications'
};

const REPOSITORY = new URL('../../../../../', import.meta.url);

const EXECUTABLES = {
  [Runtime.Rust]: {
    path: fileURLToPath(
      new URL(`target/release/examples/clients${process.platform === 'win32' ? '.exe' : ''}`, REPOSITORY)
    ),
    build: 'cargo build --release -p typeport-bench-duplex --example clients'
  },
  [Runtime.Dotnet]: {
    path: fileURLToPath(new URL('bench/duplex/dotnet/bin/Release/net10.0/Typeport.Duplex.Bench.dll', REPOSITORY)),
    build: 'dotnet build -c Release bench/duplex/dotnet'
  }
} as const;

export class ServerProcess {
  /** The sizes of the output queue that a server samples while its peer reads nothing. */
  readonly queuedBytes: number[] = [];

  private constructor(readonly port: number) {}

  static async start(runtime: Runtime, mode: ServerMode, encryption: Encryption, workers = 1): Promise<ServerProcess> {
    const [command, args] = ServerProcess.#createCommand(runtime, mode);
    const env = { ...process.env, ...encryption.createEnvironment(), SERVER_WORKERS: String(workers) };
    const child = spawn(command, args, { env, stdio: ['pipe', 'pipe', 'inherit'] });
    const lines = createInterface({ input: child.stdout });
    // EOF lets the .NET server finish hub shutdown and flush its diagnostics.
    const requestStop = runtime === Runtime.Dotnet ? () => child.stdin.end() : undefined;
    const address = await waitForStartup(child, (signal) => once(lines, 'line', { signal }), requestStop);
    const port = Number(/^(?:port )?(\d+)$/u.exec(String(address))?.[1]);

    if (!Number.isInteger(port) || port < 1 || port > 65535)
      throw new Error(`invalid ${RUNTIME_NAMES[runtime]} server port: ${address}`);

    const server = new ServerProcess(port);

    lines.on('line', (line) => {
      if (!line.startsWith('queued ')) return;
      server.queuedBytes.push(Number(line.slice(7)));
    });

    return server;
  }

  static #createCommand(runtime: Runtime, mode: ServerMode): [string, string[]] {
    if (runtime === Runtime.Node) {
      const main = fileURLToPath(new URL('main.mts', import.meta.url));

      return [process.execPath, [...process.execArgv, main, MODES[mode]]];
    }

    const { path, build } = EXECUTABLES[runtime];

    if (!existsSync(path)) throw new Error(`build the ${RUNTIME_NAMES[runtime]} server first: ${build}`);

    return runtime === Runtime.Rust ? [path, [MODES[mode]]] : ['dotnet', [path, 'serve', MODES[mode]]];
  }
}
