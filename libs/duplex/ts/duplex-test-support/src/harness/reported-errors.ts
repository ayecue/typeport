import { onTestFinished, vi } from 'vitest';

export function captureReportedErrors(expected?: Error) {
  const emitter: NodeJS.EventEmitter = process;
  const forward = emitter.emit.bind(emitter);
  const reportedErrors: unknown[] = [];
  const emit = vi.spyOn(emitter, 'emit').mockImplementation((event, ...args) => {
    if (event === 'uncaughtException') reportedErrors.push(args[0]);
    if (expected !== undefined && args[0] === expected && args[1] === 'uncaughtException') {
      if (event === 'uncaughtExceptionMonitor' || event === 'uncaughtException') return true;
    }

    // Vitest workers receive RPC replies through process.emit('message', ...).
    return forward(event, ...args);
  });

  onTestFinished(() => emit.mockRestore());

  return { emit, reportedErrors };
}
