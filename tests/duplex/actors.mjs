import { execFile, execFileSync, spawn } from 'node:child_process';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { promisify } from 'node:util';

import { repoRoot } from '../fixtures.mjs';

const execFileAsync = promisify(execFile);

const rustActor = resolve(
  repoRoot,
  process.env.CARGO_TARGET_DIR ?? 'target',
  'debug',
  process.platform === 'win32' ? 'e2e-actor.exe' : 'e2e-actor'
);
const dotnetActorProject = resolve(repoRoot, 'tests/duplex/dotnet/provider');
const dotnetActorDll = resolve(dotnetActorProject, 'bin/Debug/net10.0/Typeport.Tests.Duplex.Provider.dll');
const tsActorPath = resolve(repoRoot, 'tests/duplex/ts/actor.mts');

const RUNTIMES = ['rust', 'dotnet', 'ts'];

export const CROSS_PAIRS = RUNTIMES.flatMap((client) =>
  RUNTIMES.filter((provider) => provider !== client).map((provider) => ({ client, provider }))
);

export const MIGRATION_PAIRS = ['rust', 'ts'].flatMap((provider) =>
  RUNTIMES.filter((client) => client !== provider).map((client) => ({ client, provider }))
);

export const RELAY_TRIPLES = [
  { client: 'dotnet', relay: 'rust', provider: 'ts' },
  { client: 'ts', relay: 'rust', provider: 'dotnet' },
  { client: 'rust', relay: 'ts', provider: 'dotnet' },
  { client: 'dotnet', relay: 'ts', provider: 'rust' }
];

function networkCase({ label, transport, secure = false, untrusted = false, tls = false, suite }) {
  return {
    label,
    providerArgs: (tlsDir) => [
      'provider',
      ...transport,
      ...(secure ? ['--secure'] : []),
      ...(tls ? ['--tls', tlsDir] : [])
    ],
    clientArgs: (endpoint, tlsDir) => [
      'client',
      ...transport,
      ...(secure ? ['--secure'] : []),
      ...(untrusted ? ['--untrusted'] : []),
      ...(tls ? ['--tls', tlsDir] : []),
      ...(suite ? ['--suite', suite] : []),
      endpoint
    ]
  };
}

const BASE_TRANSPORTS = [['tcp'], ['http', 'long-poll'], ['http', 'events'], ['http', 'stream'], ['ws']];

export const DUPLEX_NETWORK_CASES = [
  ...BASE_TRANSPORTS.flatMap((transport) => {
    const baseLabel = transport.join('-');

    return [
      networkCase({ label: baseLabel, transport }),
      networkCase({ label: `${baseLabel}-noise`, transport, secure: true })
    ];
  }),
  networkCase({ label: 'tcp-tls', transport: ['tcp'], tls: true }),
  networkCase({ label: 'login_wrong_token_tcp', transport: ['tcp'], suite: 'login-wrong-token' }),
  networkCase({ label: 'login_unknown_user_tcp', transport: ['tcp'], suite: 'login-unknown-user' }),
  networkCase({
    label: 'untrusted_noise_key_tcp',
    transport: ['tcp'],
    secure: true,
    untrusted: true,
    suite: 'untrusted-key'
  }),
  networkCase({
    label: 'untrusted_noise_key_http_long_poll',
    transport: ['http', 'long-poll'],
    secure: true,
    untrusted: true,
    suite: 'untrusted-key'
  }),
  networkCase({
    label: 'untrusted_noise_key_ws',
    transport: ['ws'],
    secure: true,
    untrusted: true,
    suite: 'untrusted-key'
  })
];

let sharedTlsDir;

export function buildActors() {
  const options = { cwd: repoRoot, stdio: 'inherit' };

  execFileSync('cargo', ['build', '--quiet', '-p', 'typeport-tests-duplex', '--bin', 'e2e-actor'], options);
  execFileSync('dotnet', ['build', dotnetActorProject, '--verbosity', 'quiet'], options);
  sharedTlsDir = mkdtempSync(join(tmpdir(), 'typeport-tls-'));
  execFileSync(rustActor, ['cert', sharedTlsDir], options);
}

export function cleanupActors() {
  if (!sharedTlsDir) return;
  rmSync(sharedTlsDir, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 });
  sharedTlsDir = undefined;
}

function actorCommand(runtime, args) {
  switch (runtime) {
    case 'rust':
      return { program: rustActor, args };
    case 'dotnet':
      return { program: 'dotnet', args: [dotnetActorDll, ...args] };
    case 'ts':
      return {
        program: process.execPath,
        args: ['--conditions=source', '--import', 'tsx', tsActorPath, ...args]
      };
    default:
      throw new Error(`Unknown runtime: ${runtime}`);
  }
}

async function runClientActor(runtime, args) {
  const { program, args: fullArgs } = actorCommand(runtime, args);

  try {
    await execFileAsync(program, fullArgs, {
      cwd: repoRoot,
      timeout: 25_000,
      killSignal: 'SIGKILL',
      maxBuffer: 4 * 1024 * 1024
    });
  } catch (error) {
    const details = [error.message, error.stdout, error.stderr].filter(Boolean).join('\n');

    throw new Error(`Client actor (${runtime} ${args.join(' ')}) failed:\n${details}`);
  }
}

export async function startProviderActor(runtime, args) {
  const { program, args: fullArgs } = actorCommand(runtime, args);
  const child = spawn(program, fullArgs, { cwd: repoRoot, stdio: ['pipe', 'pipe', 'pipe'] });

  let stdout = '';
  let stderr = '';

  child.stderr.setEncoding('utf8');
  child.stderr.on('data', (chunk) => {
    stderr += chunk;
  });

  const endpoint = await new Promise((resolveReady, rejectReady) => {
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      rejectReady(
        new Error(
          `Provider actor (${runtime} ${args.join(' ')}) timed out waiting for READY.\nstdout: ${stdout}\nstderr: ${stderr}`
        )
      );
    }, 15_000);

    const onExit = (code, signal) => {
      clearTimeout(timer);
      rejectReady(
        new Error(
          `Provider actor (${runtime} ${args.join(' ')}) exited before READY (code=${code}, signal=${signal}).\nstdout: ${stdout}\nstderr: ${stderr}`
        )
      );
    };

    child.once('exit', onExit);
    child.stdout.setEncoding('utf8');
    child.stdout.on('data', (chunk) => {
      stdout += chunk;
      const match = stdout.match(/^READY (.+)\r?\n/m);

      if (!match) return;
      clearTimeout(timer);
      child.off('exit', onExit);
      resolveReady(match[1].trim());
    });
  });

  const stop = async () => {
    if (child.exitCode !== null || child.signalCode !== null) return;
    await new Promise((resolveStop) => {
      const killTimer = setTimeout(() => child.kill('SIGKILL'), 5_000);

      child.once('exit', () => {
        clearTimeout(killTimer);
        resolveStop();
      });
      child.stdin.end();
    });
  };

  return { endpoint, stop, getStderr: () => stderr };
}

export async function runStdioCase(client, provider) {
  const target = actorCommand(provider, ['provider', 'stdio']);

  await runClientActor(client, ['client', 'stdio', target.program, ...target.args]);
}

export async function runNetworkCase(client, provider, spec) {
  const server = await startProviderActor(provider, spec.providerArgs(sharedTlsDir));

  try {
    await runClientActor(client, spec.clientArgs(server.endpoint, sharedTlsDir));
  } catch (error) {
    throw new Error(`${error.message}\nProvider stderr:\n${server.getStderr()}`);
  } finally {
    await server.stop();
  }
}

export async function runMigrationCase(client, provider, { strict }) {
  const server = await startProviderActor(provider, ['provider', strict ? 'tcp-v2-strict' : 'tcp-v2']);

  try {
    await runClientActor(client, [
      'client',
      'tcp',
      '--suite',
      strict ? 'version-refusal' : 'v2-migration',
      server.endpoint
    ]);
  } catch (error) {
    throw new Error(`${error.message}\nProvider stderr:\n${server.getStderr()}`);
  } finally {
    await server.stop();
  }
}

export async function runRelayCase({ client, relay, provider }, { secure }) {
  const flags = secure ? ['--secure'] : [];
  const upstream = await startProviderActor(provider, ['provider', 'tcp', ...flags]);

  try {
    const hop = await startProviderActor(relay, ['relay', 'tcp', ...flags, upstream.endpoint]);

    try {
      await runClientActor(client, ['client', 'tcp', ...flags, hop.endpoint]);
    } catch (error) {
      throw new Error(`${error.message}\nRelay stderr:\n${hop.getStderr()}\nProvider stderr:\n${upstream.getStderr()}`);
    } finally {
      await hop.stop();
    }
  } finally {
    await upstream.stop();
  }
}
