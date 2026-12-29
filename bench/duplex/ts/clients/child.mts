import type { ChildProcess } from 'node:child_process';
import { once } from 'node:events';

import { onTestFinished } from 'vitest';

export async function waitForStartup(
  child: ChildProcess,
  ready: (signal: AbortSignal) => Promise<unknown[]>,
  requestStop?: () => void
): Promise<unknown> {
  onTestFinished(() => stopChild(child, requestStop));

  const controller = new AbortController();
  const signal = AbortSignal.any([controller.signal, AbortSignal.timeout(10_000)]);

  try {
    const [value] = await Promise.race([
      ready(signal),
      once(child, 'exit', { signal }).then(([code, reason]) => {
        throw new Error(`child exited during startup: ${code ?? reason}`);
      })
    ]);

    return value;
  } finally {
    controller.abort();
  }
}

export async function stopChild(child: ChildProcess, requestStop: () => void = () => child.kill()): Promise<void> {
  if (!child.pid || child.exitCode !== null || child.signalCode !== null) return;

  const exit = once(child, 'exit', { signal: AbortSignal.timeout(5000) });

  try {
    requestStop();
    await exit;
  } finally {
    if (child.exitCode === null && child.signalCode === null) child.kill('SIGKILL');
  }
}
