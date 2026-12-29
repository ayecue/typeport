import { fork, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';

import { stopChild, waitForStartup } from '../child.mjs';
import type { Encryption } from '../encryption.mjs';

export enum Workload {
  Busy,
  Large,
  Paced,
  PacedMultibyte,
  Paused,
  Reconnecting,
  Slow
}

export const WORKLOAD_NAMES = {
  [Workload.Busy]: 'busy',
  [Workload.Large]: 'large',
  [Workload.Paced]: 'paced',
  [Workload.PacedMultibyte]: 'paced multibyte',
  [Workload.Paused]: 'paused',
  [Workload.Reconnecting]: 'reconnecting',
  [Workload.Slow]: 'slow'
} as const;

/** Creates traffic beside the measured clients, in a process of its own so it takes none of their time. */
export class LoadProcess {
  readonly #child: ChildProcess;

  private constructor(child: ChildProcess) {
    this.#child = child;
  }

  static async start(port: number, workload: Workload, encryption: Encryption): Promise<LoadProcess> {
    const main = fileURLToPath(new URL('main.mts', import.meta.url));
    const child = fork(main, [String(port), WORKLOAD_NAMES[workload]], {
      env: { ...process.env, ...encryption.createEnvironment() },
      execArgv: process.execArgv.filter((argument) => !argument.startsWith('--cpu-prof'))
    });
    const message = await waitForStartup(child, (signal) => once(child, 'message', { signal }));

    if (message !== 'ready') throw new Error(`unexpected load process response: ${message}`);

    return new LoadProcess(child);
  }

  async stop(): Promise<void> {
    const child = this.#child;

    if (!child.connected) throw new Error('load process exited before the measurement ended');
    await stopChild(child, () => child.send('stop'));

    if (child.exitCode !== 0) throw new Error(`load process exited with ${child.exitCode ?? child.signalCode}`);
  }
}
