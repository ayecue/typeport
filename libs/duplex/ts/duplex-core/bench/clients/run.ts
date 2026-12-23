import { type ChildProcess, execFileSync, fork, spawn } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { setTimeout as delay } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

import { DEFAULT_LIMITS } from '../../src/channel/options.js';
import type { Workload } from './load.js';

type Group = [Workload, number];

const cases: Record<string, Group[]> = {
  ...Object.fromEntries([1, 10, 50, 100, 500].map((n) => [`small-${n}`, [['small', n]] as Group[]])),
  large: [
    ['small', 10],
    ['large', 1]
  ],
  paced: [
    ['small', 10],
    ['paced', 1]
  ],
  'paced-utf8': [
    ['small', 10],
    ['paced-utf8', 1]
  ],
  paused: [
    ['small', 10],
    ['paused', 1]
  ],
  streams: [['stream', 10]],
  'send-all': [['stream', 10]],
  mixed: [
    ['stream', 10],
    ['slow', 2]
  ],
  churn: [
    ['small', 10],
    ['churn', 1]
  ]
};

const [runtime = 'node', ...selected] = process.argv.slice(2);
const duration = Number(process.env.DURATION_MS ?? 3000);
const workers = Number(process.env.WORKERS ?? 5);
const serverWorkers = Number(process.env.SERVER_WORKERS ?? 1);
const isolateBulk = process.env.ISOLATE_BULK === '1';
const streamWindow = process.env.STREAM_WINDOW === 'default' ? undefined : Number(process.env.STREAM_WINDOW ?? 16);
const inFlight = Number(process.env.IN_FLIGHT ?? 1);
const encryption = process.env.ENCRYPTION ?? 'none';
const cipher = process.env.TLS_CIPHER ?? 'TLS_AES_256_GCM_SHA384';

if (runtime !== 'node' && runtime !== 'rust' && runtime !== 'dotnet') throw new Error('expected node, rust or dotnet');
if (runtime === 'dotnet' && encryption === 'tls') throw new Error('the .NET TLS benchmark creates its own certificate');
if (!Number.isSafeInteger(serverWorkers) || serverWorkers < 1 || (serverWorkers > 1 && runtime !== 'node'))
  throw new Error('expected a positive SERVER_WORKERS count (only Node supports multiple workers)');
if (isolateBulk && serverWorkers !== 1) throw new Error('use either ISOLATE_BULK=1 or multiple SERVER_WORKERS');
if (!Number.isInteger(duration) || duration < 500 || !Number.isInteger(workers) || workers < 1)
  throw new Error('expected DURATION_MS >= 500 and WORKERS >= 1');
if (streamWindow !== undefined && (!Number.isSafeInteger(streamWindow) || streamWindow < 1))
  throw new Error('expected STREAM_WINDOW to be a positive integer or default');
if (!Number.isInteger(inFlight) || inFlight < 1 || inFlight > DEFAULT_LIMITS.pendingItems)
  throw new Error(`expected IN_FLIGHT between 1 and ${DEFAULT_LIMITS.pendingItems}`);

if (!['none', 'noise', 'tls'].includes(encryption)) throw new Error('expected ENCRYPTION to be none, noise or tls');

function createCredentials(): string {
  const folder = mkdtempSync(join(tmpdir(), 'duplex-tls-'));
  const key = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', 'key.pem'];
  const certificate = ['-out', 'cert.pem', '-days', '2', '-subj', '/CN=localhost'];
  const name = ['-addext', 'subjectAltName=DNS:localhost'];

  execFileSync('openssl', ['req', '-x509', ...key, ...certificate, ...name], { cwd: folder, stdio: 'ignore' });

  return folder;
}

function spawnServerProcess(mode: 'streams' | 'send-all' | 'borrowed' | 'owned' | 'notifications') {
  const args = [mode];

  if (runtime === 'dotnet') {
    const dll = new URL(
      '../../../../dotnet/duplex-bench/bin/Release/net10.0/Typeport.Duplex.Bench.dll',
      import.meta.url
    );

    return spawn('dotnet', [fileURLToPath(dll), 'serve'], { stdio: ['pipe', 'pipe', 'inherit'] });
  }

  if (runtime === 'rust') {
    const binary = new URL('../../../../../../target/release/examples/clients', import.meta.url);

    return spawn(fileURLToPath(binary), args, { stdio: ['ignore', 'pipe', 'inherit'] });
  }

  return spawn(process.execPath, [...process.execArgv, 'bench/clients/server.ts', ...args], {
    stdio: ['ignore', 'pipe', 'inherit']
  });
}

function readResourceUsage(pids: number[]) {
  const stats = execFileSync('ps', ['-p', pids.join(','), '-o', 'time=,rss='], { encoding: 'utf8' });
  let seconds = 0;
  let rssMiB = 0;

  const rows = stats.trim().split('\n');

  if (rows.length !== pids.length) throw new Error('missing server process');
  for (const row of rows) {
    const [time, rss] = row.trim().split(/\s+/);

    seconds += time!.split(':').reduce((total, part) => total * 60 + Number(part), 0);
    rssMiB += Number(rss) / 1024;
  }

  return { seconds, rssMiB, at: performance.now() };
}

function calculatePercentiles(sample: Float64Array) {
  sample.sort();

  const getPercentile = (p: number) => sample[Math.ceil(sample.length * p) - 1]!;

  return { p50: getPercentile(0.5), p95: getPercentile(0.95), p99: getPercentile(0.99) };
}

function summarize(workload: Workload, samples: Float64Array[]) {
  if (samples.some((sample) => !sample.length)) throw new Error(`no ${workload} samples`);

  const total = samples.reduce((sum, sample) => sum + sample.length, 0);
  const pooled = new Float64Array(total);
  let offset = 0;
  const clients = samples.map((sample) => {
    pooled.set(sample, offset);
    offset += sample.length;

    return { count: sample.length, ...calculatePercentiles(sample) };
  });
  const squares = clients.reduce((sum, client) => sum + client.count ** 2, 0);

  return {
    workload,
    perSecond: (total * 1000) / duration,
    fairness: total ** 2 / (clients.length * squares),
    ...calculatePercentiles(pooled),
    clients
  };
}

async function measure(name: string, groups: Group[]) {
  const workload = groups[0]![0];
  const defaultMode = workload === 'stream' ? 'streams' : 'owned';
  const mode = name === 'borrowed' || name === 'send-all' ? name : defaultMode;
  const isBulk = (workload: Workload) => workload === 'large' || workload === 'paced' || workload === 'paced-utf8';
  const separate = isolateBulk && groups.some(([workload]) => isBulk(workload));
  const servers = [spawnServerProcess(workload === 'notifications' ? 'notifications' : mode)];

  if (separate) servers.push(spawnServerProcess(mode));

  const children: ChildProcess[] = [...servers];
  let fail!: (error: Error) => void;
  const failure = new Promise<never>((_, reject) => {
    fail = reject;
  });
  let phase = 'server startup';
  const timeout = setTimeout(() => fail(new Error(`timeout: ${name} during ${phase}`)), duration + 20000);
  const observe = (child: ChildProcess, isServer = false) => {
    child.on('error', fail);
    child.on('exit', (code) => {
      if (code === 0 && !isServer) return;
      fail(new Error(`${name}: process ${child.pid} exited with ${code}`));
    });
  };

  try {
    const queued: number[] = [];
    const pids: number[] = [];
    const addresses = servers.map(async (server) => {
      observe(server, true);

      const lines = createInterface({ input: server.stdout });

      lines.on('line', (line) => {
        if (!line.startsWith('queued ')) return;
        queued.push(Number(line.slice(7)));
      });

      const [address] = await once(lines, 'line');
      const [port, ...workerPids] = String(address)
        .replace(/^port /u, '')
        .split(' ');

      if (!port || (serverWorkers > 1 && workerPids.length !== serverWorkers))
        throw new Error('invalid server address');
      pids.push(server.pid!, ...workerPids.map(Number));

      return port;
    });
    const ports = await Promise.race([Promise.all(addresses), failure]);

    phase = 'handshake';

    const loads = groups.flatMap(([workload, n]) => {
      const port = ports[separate && isBulk(workload) ? 1 : 0]!;
      const size = Math.min(n, workers);

      return Array.from({ length: size }, (_, index) => {
        const count = Math.floor(n / size) + Number(index < n % size);
        const args = [port, workload, String(count), String(streamWindow ?? 'default'), String(inFlight)];
        const child = fork('bench/clients/load.ts', args, { serialization: 'advanced' });

        children.push(child);
        observe(child);

        return { child, workload, ready: once(child, 'message') };
      });
    });

    await Promise.race([Promise.all(loads.map((load) => load.ready)), failure]);
    phase = 'load';

    const start = performance.now() + 1000;
    const results = loads.map(({ child }) => {
      const result = new Promise<Float64Array[]>((resolve, reject) => {
        child.once('message', resolve);
        child.once('exit', () => reject(new Error(`${name}: worker closed without results`)));
      });

      child.send({ start: performance.timeOrigin + start, duration });

      return result;
    });

    const completed = Promise.race([Promise.all(results), failure]);

    await Promise.race([delay(Math.max(0, start - performance.now())), completed]);
    queued.length = 0;

    const initial = readResourceUsage(pids);
    let peak = initial.rssMiB;
    let final = initial;

    while (final.at < start + duration) {
      await Promise.race([delay(Math.min(250, start + duration - final.at)), failure]);
      final = readResourceUsage(pids);
      peak = Math.max(peak, final.rssMiB);
    }

    phase = 'results';

    const replies = await completed;
    const summaries = groups
      .filter(([workload]) => workload !== 'paused')
      .map(([workload]) => {
        const samples = replies.flatMap((data, i) => (loads[i]!.workload === workload ? data : []));

        return summarize(workload, samples);
      });

    if (name === 'paused' && queued.filter((bytes) => bytes > 0).length < Math.floor(duration / 500))
      throw new Error('no sustained backpressure observed');

    const cpu = ((final.seconds - initial.seconds) * 100000) / (final.at - initial.at);

    console.log(
      JSON.stringify({
        runtime,
        name,
        duration,
        workers,
        serverWorkers,
        isolatedBulk: separate,
        streamWindow: streamWindow ?? 'default',
        inFlight: groups.some(([kind]) => kind === 'small') ? inFlight : 1,
        encryption: encryption === 'tls' ? cipher : encryption,
        cpu,
        peakMiB: peak,
        queued,
        groups: summaries
      })
    );
  } finally {
    clearTimeout(timeout);
    for (const child of children) child.kill();
  }
}

if (runtime === 'rust') cases.borrowed = cases.large!;

const notifications: Record<string, Group[]> = Object.fromEntries(
  [1, 10, 100, 500].map((n) => [`notify-${n}`, [['notifications', n]] as Group[]])
);
const available = runtime === 'dotnet' ? notifications : { ...cases, ...notifications };
const defaults = runtime === 'dotnet' ? notifications : cases;

const credentials = encryption === 'tls' ? createCredentials() : undefined;

if (credentials) Object.assign(process.env, { TLS_CREDENTIALS: credentials, TLS_CIPHER: cipher });
try {
  for (const name of selected.length ? selected : Object.keys(defaults)) {
    const groups = available[name];

    if (!groups) throw new Error(`unknown case: ${name}`);
    await measure(name, groups);
  }
} finally {
  if (credentials) rmSync(credentials, { recursive: true });
}
