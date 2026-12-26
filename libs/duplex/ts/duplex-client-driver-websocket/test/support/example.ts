import { execFileSync, spawn, type ChildProcessByStdio } from 'node:child_process';
import { join } from 'node:path';
import type { Readable, Writable } from 'node:stream';

import { inject } from 'vitest';

const EXAMPLE = 'websocket-provider';
const LISTENING_LINE = /^listening (\S+)$/m;

export const BUILD_TIMEOUT = 600_000;

export class CalculatorExample {
  private constructor(
    readonly url: string,
    private readonly child: ChildProcessByStdio<Writable, Readable, null>
  ) {}

  static build(): void {
    execFileSync(
      'cargo',
      ['build', '--locked', '--quiet', '--package', 'duplex-provider-driver-websocket', '--example', EXAMPLE],
      {
        cwd: inject('rust'),
        stdio: 'inherit'
      }
    );
    execFileSync(CalculatorExample.#resolvePath(), { input: '', stdio: ['pipe', 'ignore', 'inherit'] });
  }

  static async start(allowOrigin?: string): Promise<CalculatorExample> {
    const env = allowOrigin === undefined ? process.env : { ...process.env, ALLOW_ORIGIN: allowOrigin };
    const child = spawn(CalculatorExample.#resolvePath(), [], {
      stdio: ['pipe', 'pipe', 'inherit'],
      env
    });
    const url = await new Promise<string>((resolve, reject) => {
      let printedOutput = '';

      child.stdout.on('data', (bytes: Buffer) => {
        printedOutput += bytes.toString();

        const listeningLine = LISTENING_LINE.exec(printedOutput);

        if (listeningLine === null) return;
        resolve(listeningLine[1]!);
      });
      child.once('exit', () => reject(new Error('the calculator exited')));
    });

    return new CalculatorExample(url, child);
  }

  stop(): void {
    this.child.kill();
  }

  static #resolvePath(): string {
    const target = process.env.CARGO_TARGET_DIR ?? inject('target');

    return join(target, 'debug', 'examples', EXAMPLE);
  }
}
