import { writeFileSync } from 'node:fs';
import type { Profiler } from 'node:inspector';
import { Session } from 'node:inspector/promises';
import { Bench } from 'tinybench';

import { groups } from './groups.js';

const [filter, rounds = '2000'] = process.argv.slice(2);
const selectedCases = groups
  .flatMap((group) => group.cases.map((entry) => ({ label: `${group.name} / ${entry.name}`, entry })))
  .filter(({ label }) => label.toLowerCase().includes((filter ?? '').toLowerCase()));

if (selectedCases.length !== 1)
  throw new Error(`select one case of: ${selectedCases.map(({ label }) => label).join(', ')}`);

const { label, entry } = selectedCases[0]!;
const runIteration = await entry.createIteration();

const session = new Session();
let profile: Profiler.Profile;
const bench = new Bench({
  iterations: Number(rounds),
  warmupIterations: Math.ceil(Number(rounds) / 10),
  time: 0,
  warmupTime: 0,
  throws: true,
  async setup(_, mode) {
    if (mode !== 'run') return;
    await session.post('Profiler.start');
  },
  async teardown(_, mode) {
    if (mode !== 'run') return;

    ({ profile } = await session.post('Profiler.stop'));
  }
});

session.connect();
try {
  await session.post('Profiler.enable');
  await session.post('Profiler.setSamplingInterval', { interval: 50 });
  bench.add(label, runIteration, { async: true });
  await bench.run();
  writeFileSync(process.env.OUT ?? 'bench.cpuprofile', JSON.stringify(profile!));
  console.table(bench.table());

  const top = Number(process.env.TOP ?? 35);
  const samples = profile!.samples?.length ?? 0;
  const frames = profile!.nodes
    .filter((node) => node.hitCount)
    .sort((a, b) => b.hitCount! - a.hitCount!)
    .slice(0, top);

  for (const { callFrame, hitCount } of frames) {
    const { functionName, url, lineNumber } = callFrame;
    const share = ((hitCount! * 100) / samples).toFixed(1);

    console.log(`${share}%  ${functionName || '(anonymous)'} ${url}:${lineNumber + 1}`);
  }
} finally {
  session.disconnect();
}
