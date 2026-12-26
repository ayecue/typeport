import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const SOURCE = new URL('../../src/', import.meta.url);
const RELATIVE_IMPORT = /from '(\.[^']+)\.js'/g;

/** Lists the files that a module reaches through relative imports, including type imports. */
export function listImports(entry: string): string[] {
  const files = new Set([entry]);

  for (const file of files)
    for (const [, path] of readFileSync(new URL(file, SOURCE), 'utf8').matchAll(RELATIVE_IMPORT))
      files.add(fileURLToPath(new URL(`${path}.ts`, new URL(file, SOURCE))).slice(fileURLToPath(SOURCE).length));

  return [...files].sort();
}
