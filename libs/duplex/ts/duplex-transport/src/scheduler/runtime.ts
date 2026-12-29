import type { Scheduler } from './contract.js';

export class RuntimeScheduler implements Scheduler {
  defer(task: () => void): void {
    queueMicrotask(task);
  }

  scheduleNextTurn(task: () => void): void {
    const setImmediateFunction = (globalThis as { setImmediate?: (task: () => void) => unknown }).setImmediate;

    if (setImmediateFunction !== undefined) {
      setImmediateFunction(task);

      return;
    }

    if (typeof MessageChannel !== 'undefined') {
      const messageChannel = new MessageChannel();

      messageChannel.port1.onmessage = (): void => {
        messageChannel.port1.onmessage = null;
        messageChannel.port1.close();
        messageChannel.port2.close();
        task();
      };

      messageChannel.port2.postMessage(undefined);

      return;
    }

    setTimeout(task, 0);
  }

  scheduleInterval(period: number, task: () => void): () => void {
    const timer = setInterval(task, period);

    return () => clearInterval(timer);
  }

  scheduleTimeout(delay: number, task: () => void): () => void {
    const timer = setTimeout(task, delay);

    return () => clearTimeout(timer);
  }

  getTime(): number {
    return performance.now();
  }
}
