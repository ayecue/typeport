import { execFile } from 'node:child_process';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { promisify } from 'node:util';

const PACKAGE_FOLDER = fileURLToPath(new URL('../../', import.meta.url));

/** The examples as JavaScript in a temporary folder, without their TypeScript sources. */
export class CompiledExamples {
  readonly #folder: string;

  private constructor(folder: string) {
    this.#folder = folder;
  }

  static async compile(): Promise<CompiledExamples> {
    const examples = new CompiledExamples(await mkdtemp(join(tmpdir(), 'duplex-examples-')));

    try {
      await examples.#emit();
    } catch (error) {
      await examples.remove();
      throw error;
    }

    return examples;
  }

  async importModule<Module>(path: string): Promise<Module> {
    const { href } = pathToFileURL(join(this.#folder, 'dist/examples', path));

    return (await import(/* @vite-ignore */ href)) as Module;
  }

  async remove(): Promise<void> {
    await rm(this.#folder, { recursive: true, force: true });
  }

  /** `typecheck` covers the examples, so this neither checks them nor loads what they import only types from. */
  async #emit(): Promise<void> {
    const compiler = join(dirname(createRequire(import.meta.url).resolve('typescript/package.json')), 'bin/tsc');
    const configuration = {
      extends: join(PACKAGE_FOLDER, 'tsconfig.json'),
      compilerOptions: {
        rootDir: PACKAGE_FOLDER,
        outDir: join(this.#folder, 'dist'),
        declaration: false,
        noCheck: true,
        noResolve: true,
        types: []
      },
      files: [],
      include: [join(PACKAGE_FOLDER, 'examples')]
    };

    await writeFile(join(this.#folder, 'package.json'), JSON.stringify({ type: 'module' }));
    await writeFile(join(this.#folder, 'tsconfig.json'), JSON.stringify(configuration));
    await promisify(execFile)(process.execPath, [compiler, '-p', this.#folder]);
  }
}
