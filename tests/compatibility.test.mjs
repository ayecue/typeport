import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { after, before, describe, test } from 'node:test';

import {
  buildActors,
  cleanupActors,
  CROSS_PAIRS,
  DUPLEX_NETWORK_CASES,
  MIGRATION_PAIRS,
  RELAY_TRIPLES,
  runMigrationCase,
  runNetworkCase,
  runRelayCase,
  runStdioCase
} from './duplex/actors.mjs';
import { BROWSER_CASES, BROWSER_PROVIDERS, createBrowserSession, hasChromium } from './duplex/browser.mjs';
import { repoRoot, validateSharedFixtures } from './fixtures.mjs';

test('should validate shared fixtures and schemas', validateSharedFixtures);

for (const project of ['Generator', 'Typecast', 'Typedef']) {
  const area = project.toLowerCase();

  test(`should preserve ${area} compatibility across runtimes`, (context) => {
    const folder = mkdtempSync(join(tmpdir(), `typeport-${area}-`));
    const typescript = join(folder, 'typescript');
    const projectPath = `tests/${area}/dotnet/Typeport.Tests.${project}.csproj`;
    const run = (command, args, env = {}) =>
      execFileSync(command, args, {
        cwd: repoRoot,
        env: { ...process.env, TYPEPORT_EXCHANGE: folder, ...env },
        stdio: 'inherit'
      });

    context.after(() => rmSync(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }));
    mkdirSync(typescript);

    // Rust writes -> .NET reads & writes -> TS reads & writes -> .NET reads TS -> Rust reads back .NET & TS.
    run('cargo', ['test', '--quiet', '-p', `typeport-tests-${area}`]);
    run('dotnet', ['test', '--project', projectPath]);
    run(process.execPath, [
      'node_modules/vitest/vitest.mjs',
      'run',
      '--config',
      'presets/vitest.config.ts',
      `./tests/${area}/ts/`
    ]);
    run('dotnet', ['test', '--project', projectPath, '--no-build'], { TYPEPORT_EXCHANGE: typescript });
    run('cargo', ['test', '--quiet', '-p', `typeport-tests-${area}`], { TYPEPORT_EXCHANGE_VERIFY: '1' });
  });
}

describe('duplex_cross_language_e2e_matrix', { concurrency: 4 }, () => {
  before(buildActors);
  after(cleanupActors);

  for (const { client, provider } of CROSS_PAIRS) {
    test(`stdio_${client}_client_to_${provider}_provider`, () => runStdioCase(client, provider));

    for (const spec of DUPLEX_NETWORK_CASES) {
      test(`${spec.label}_${client}_client_to_${provider}_provider`, () => runNetworkCase(client, provider, spec));
    }
  }

  for (const { client, provider } of MIGRATION_PAIRS) {
    test(`v2_migration_${client}_client_to_${provider}_v2_provider`, () =>
      runMigrationCase(client, provider, { strict: false }));
    test(`version_refusal_${client}_client_to_${provider}_v2_strict_provider`, () =>
      runMigrationCase(client, provider, { strict: true }));
  }

  for (const triple of RELAY_TRIPLES) {
    const label = `${triple.client}_to_${triple.relay}_relay_to_${triple.provider}`;

    test(`relay_tcp_${label}`, () => runRelayCase(triple, { secure: false }));
    test(`relay_tcp_noise_${label}`, () => runRelayCase(triple, { secure: true }));
  }

  describe('browser_chromium_e2e', { concurrency: 2, skip: !hasChromium() }, () => {
    const browser = createBrowserSession();

    before(() => browser.start());
    after(() => browser.close());

    for (const provider of BROWSER_PROVIDERS) {
      for (const spec of BROWSER_CASES) {
        test(`browser_${spec.label}_to_${provider}_provider`, () => browser.runCase(provider, spec));
      }
    }
  });
});
