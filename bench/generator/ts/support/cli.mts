import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { onTestFinished } from 'vitest';

const executable = process.platform === 'win32' ? 'typeport.exe' : 'typeport';
const EXECUTABLE = fileURLToPath(new URL(`../../../../target/release/${executable}`, import.meta.url));

export class GeneratorCli {
  readonly #folder: string;
  readonly #output: string;

  constructor() {
    if (!existsSync(EXECUTABLE)) throw new Error('build the CLI first: cargo build --release -p typeport-cli');
    this.#folder = mkdtempSync(join(tmpdir(), 'typeport-bench-'));
    this.#output = join(this.#folder, 'output');
    onTestFinished(() => rmSync(this.#folder, { recursive: true }));
  }

  run(...args: string[]): void {
    execFileSync(EXECUTABLE, args, { stdio: ['ignore', 'ignore', 'inherit'] });
  }

  generate(schema: string, options: readonly string[] = []): void {
    this.run('generate', 'ts', schema, '--out', this.#output, ...options);
  }

  clearOutput(): void {
    rmSync(this.#output, { recursive: true, force: true });
  }

  listOutput(): string[] {
    return readdirSync(this.#output);
  }

  /** Records a schema of structs that each contain the one before. */
  createSchema(structCount: number): string {
    const folder = join(this.#folder, `structs${structCount}`);
    const structs = Array.from({ length: structCount }, (_, index) => {
      const parent = index === 0 ? '' : `    parent: Item${index - 1}?,\n`;

      return `struct Item${index} {\n    name: string(1..=32),\n    counts: list<u64>,\n    note?: string,\n${parent}}\n`;
    });

    mkdirSync(folder);
    writeFileSync(join(folder, 'model.schema'), structs.join('\n'));
    this.run('commit', '--confirmed', folder);

    return folder;
  }
}
