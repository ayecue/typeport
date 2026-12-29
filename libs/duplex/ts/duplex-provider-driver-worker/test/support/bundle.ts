import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { build, type BuildOptions } from 'esbuild';

function resolveOptions(entry: string): BuildOptions {
  return {
    entryPoints: [fileURLToPath(new URL(`./${entry}.ts`, import.meta.url))],
    bundle: true,
    target: 'es2022',
    conditions: ['source'],
    logLevel: 'warning'
  };
}

/** Fails if browser code imports a module of Node. */
export async function bundleForBrowser(entry: string, globalName?: string): Promise<string> {
  const result = await build({
    ...resolveOptions(entry),
    platform: 'browser',
    format: 'iife',
    globalName,
    write: false
  });

  return result.outputFiles![0]!.text;
}

/** Runs the TypeScript entries of a thread or child process. */
export class NodeBundle {
  private constructor(private readonly folder: string) {}

  static async create(...entries: string[]): Promise<NodeBundle> {
    const bundle = new NodeBundle(await mkdtemp(join(tmpdir(), 'duplex-worker-')));

    for (const entry of entries)
      await build({ ...resolveOptions(entry), platform: 'node', format: 'esm', outfile: bundle.resolve(entry) });

    return bundle;
  }

  resolve(entry: string): string {
    return join(this.folder, `${entry}.mjs`);
  }

  remove(): Promise<void> {
    return rm(this.folder, { recursive: true, force: true });
  }
}
