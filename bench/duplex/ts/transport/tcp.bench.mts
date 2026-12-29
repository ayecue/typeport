import { test, type BenchRegistration } from 'vitest';

import type { provider } from '../support/calculator.mjs';
import { connectTcp } from '../support/connections.mjs';
import { Confirmer, createConfirm } from '../support/routers.mjs';

const KIBIBYTE = 1024;

const small = Array<provider.Confirm>(128).fill(createConfirm(32));
const large = createConfirm(KIBIBYTE * KIBIBYTE);

test.for<{ name: string; requests: readonly provider.Confirm[]; smallIndex?: number }>([
  { name: 'a request of 32 bytes', requests: [createConfirm(32)] },
  { name: 'a request of 64 KiB', requests: [createConfirm(64 * KIBIBYTE)] },
  { name: 'a request of 256 KiB', requests: [createConfirm(256 * KIBIBYTE)] },
  { name: 'a request of 4 MiB', requests: [createConfirm(4096 * KIBIBYTE)] },
  { name: 'a multibyte request of 256 KiB', requests: [createConfirm(256 * KIBIBYTE, '界')] },
  { name: '128 small requests', requests: small, smallIndex: 0 },
  { name: 'a request of 1 MiB before 128 small ones', requests: [large, ...small], smallIndex: 1 },
  { name: 'a request of 1 MiB after 128 small ones', requests: [...small, large], smallIndex: 0 }
])('should respond over TCP to $name', async ({ requests, smallIndex }, { bench }) => {
  const { user, calculator } = await connectTcp();
  let responses: Promise<boolean>[] = [];

  user.use(new Confirmer());

  const submit = () => {
    responses = requests.map((request) => calculator.send(request));
  };

  const complete = async () => {
    if (!(await Promise.all(responses)).every(Boolean)) throw new Error('incomplete request');
  };

  const benchmarks: BenchRegistration<string>[] = [
    bench('submission', { afterEach: complete }, submit),
    bench('all responses', async () => {
      submit();
      await complete();
    })
  ];

  if (smallIndex !== undefined) {
    benchmarks.push(
      bench('first small response', { afterEach: complete }, async () => {
        submit();
        await responses[smallIndex];
      })
    );
  }

  const results = await bench.compare(...benchmarks, { retainSamples: true });

  for (const { name } of benchmarks) {
    const { p50, samples } = results.get(name).latency;

    if (!samples?.length) throw new Error(`missing TCP latency samples for ${name}`);

    // Tinybench returns sorted millisecond samples. Use the nearest rank for p95.
    const p95 = samples[Math.ceil(samples.length * 0.95) - 1]!;

    console.log(`${name}: p50 ${(p50 * 1000).toFixed(2)} µs, p95 ${(p95 * 1000).toFixed(2)} µs`);
  }
});
