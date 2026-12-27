import { spawn, type ChildProcess } from 'node:child_process';

import { onTestFinished } from 'vitest';

export const IDLE_CHILD = 'process.stdin.resume(); process.stdin.on("end", () => process.exit(0));';
export const STDERR_CHILD = 'process.stderr.write("alpha\\r\\núltimo", () => process.exit(0));';

export enum ChildStdio {
  Pipe,
  Ignore
}

export function createPipeChild(script = IDLE_CHILD, stdio = ChildStdio.Pipe): ChildProcess {
  const child = spawn(process.execPath, ['-e', script], { stdio: stdio === ChildStdio.Pipe ? 'pipe' : 'ignore' });

  onTestFinished(() => {
    if (child.exitCode !== null || child.signalCode !== null) return;

    child.kill('SIGKILL');
  });

  return child;
}
