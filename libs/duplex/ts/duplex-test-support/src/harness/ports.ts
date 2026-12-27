import { onTestFinished } from 'vitest';

export function createPorts(): MessageChannel {
  const pair = new MessageChannel();

  onTestFinished(() => {
    pair.port1.close();
    pair.port2.close();
  });

  return pair;
}

export function createPort(): MessagePort {
  return createPorts().port1;
}
