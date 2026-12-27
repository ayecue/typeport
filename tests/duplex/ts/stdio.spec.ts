import { execFileSync } from 'node:child_process';
import { resolve } from 'node:path';

import { ClientProcess } from '@typeport/duplex-client-driver-worker/process';
import { describe, beforeAll, expect, it, onTestFinished } from 'vitest';

import {
  Divide,
  DivisionFailure,
  Quotient,
  UserChannel
} from '../../../libs/duplex/ts/duplex-channel/test/calculator.client.generated.js';
import { ConfirmationRouter } from './support/confirmation.js';

describe('division over stdio', () => {
  const provider = resolve('tests/duplex/dotnet/provider');
  const example = 'stdio-calculator';
  const rust = resolve(
    process.env.CARGO_TARGET_DIR ?? 'target',
    'debug',
    'examples',
    process.platform === 'win32' ? `${example}.exe` : example
  );

  const buildTimeout = 600_000;

  beforeAll(
    () => {
      const options = { stdio: 'inherit', timeout: buildTimeout, killSignal: 'SIGKILL' } as const;

      execFileSync(
        'cargo',
        ['build', '--quiet', '-p', 'duplex-provider-driver-stream', '--features', 'stdio', '--example', example],
        options
      );
      execFileSync('dotnet', ['build', provider, '--verbosity', 'quiet'], options);
    },
    2 * buildTimeout + 10_000
  );

  it.each([
    { runtime: 'rust', program: rust, args: [] },
    {
      runtime: 'dotnet',
      program: 'dotnet',
      args: [resolve(provider, 'bin/Debug/net10.0/Typeport.Tests.Duplex.Provider.dll')]
    }
  ])('should route division replies from $runtime', { timeout: 15_000 }, async ({ program, args }) => {
    const host = ClientProcess.spawn({ program, args });

    onTestFinished(async () => {
      await host.kill();
    });

    const router = new ConfirmationRouter();
    const user = new UserChannel(host.transport, { routers: [router], healthCheck: false });

    host.start();

    const quotient = user.send(new Divide({ dividend: 301n, divisor: 3n, precision: 12 }));
    const failure = user.send(new Divide({ dividend: 301n, divisor: 0n }));
    const refused = user.send(new Divide({ dividend: 302n, divisor: 3n }));

    await Promise.all([
      expect(quotient).resolves.toStrictEqual(new Quotient.WithRemainder({ value: 100n, remainder: 1n })),
      expect(failure).rejects.toMatchObject({ failure: DivisionFailure.ByZero }),
      expect(refused).rejects.toMatchObject({ failure: DivisionFailure.Refusal })
    ]);
    expect([...router.questions].sort()).toEqual(['divide 301 by 3?', 'divide 302 by 3?']);
    expect(await host.stop(), host.stderrTail).toEqual({ code: 0, signal: null, isKilled: false });
  });
});
