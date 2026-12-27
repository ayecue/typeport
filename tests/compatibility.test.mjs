import { execFileSync } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

for (const project of ['Duplex', 'Generator', 'Typecast', 'Typedef']) {
  const area = project.toLowerCase();

  test(`should_preserve_${area}_compatibility_across_runtimes`, (context) => {
    const folder = mkdtempSync(join(tmpdir(), `typeport-${area}-`));
    context.after(() => rmSync(folder, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 }));
    const options = {
      cwd: new URL('../', import.meta.url),
      env: { ...process.env, TYPEPORT_EXCHANGE: folder },
      stdio: 'inherit'
    };

    const projectPath = `tests/${area}/dotnet/Typeport.Tests.${project}.csproj`;
    const typescript = join(folder, 'typescript');
    mkdirSync(typescript);

    // Both producers use the same .NET decoder. TypeScript also reads the .NET result.
    execFileSync('cargo', ['test', '--quiet', '-p', `typeport-tests-${area}`], options);
    execFileSync('dotnet', ['test', '--project', projectPath], options);
    execFileSync(
      process.execPath,
      ['node_modules/vitest/vitest.mjs', 'run', '--config', 'presets/vitest.config.ts', `./tests/${area}/ts/`],
      options
    );
    execFileSync('dotnet', ['test', '--project', projectPath, '--no-build'], {
      ...options,
      env: { ...process.env, TYPEPORT_EXCHANGE: typescript }
    });
  });
}
