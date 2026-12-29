import { fileURLToPath } from 'node:url';

import { expect, test } from 'vitest';

import { GeneratorCli } from './support/cli.mjs';

const FIXTURES = new URL('../../../tests/', import.meta.url);
// Starting a process varies more than the code of most cases takes.
const RUN_OPTIONS = { time: 3000 };
const CODECS = ['--codec', 'binary,json'];

function resolveFixture(path: string): string {
  return fileURLToPath(new URL(path, FIXTURES));
}

test('should generate TypeScript from the fixtures', async ({ bench }) => {
  const cli = new GeneratorCli();
  const catalog = resolveFixture('typedef/fixtures/catalog');
  const migration = resolveFixture('typedef/fixtures/migration');
  const calculator = resolveFixture('duplex/fixtures/calculator');
  const hooks = { beforeEach: () => cli.clearOutput() };

  await bench.compare(
    // The time that every run spends on the process alone.
    bench('process start', () => cli.run('--version')),
    bench('types', hooks, () => cli.generate(catalog)),
    bench('types and codecs', hooks, () => cli.generate(catalog, CODECS)),
    bench('migrations', hooks, () => cli.generate(migration, ['--migrations'])),
    bench('protocol', hooks, () => cli.generate(calculator, ['--role', 'client'])),
    RUN_OPTIONS
  );

  expect(cli.listOutput()).toEqual(['calculator.client.ts']);
});

test.for([10, 100, 1000])('should generate TypeScript from %i structs', async (count, { bench }) => {
  const cli = new GeneratorCli();
  const schema = cli.createSchema(count);

  await bench.compare(
    bench('new files', { beforeEach: () => cli.clearOutput() }, () => cli.generate(schema, CODECS)),
    bench('unchanged files', () => cli.generate(schema, CODECS)),
    RUN_OPTIONS
  );

  expect(cli.listOutput()).toEqual([`structs${count}.ts`]);
});
