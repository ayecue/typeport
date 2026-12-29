import type { StreamListener } from '../../src/index.js';

export const limits = Object.freeze({ host: '127.0.0.1', port: 0, maxConnections: 1, backlog: 8, idleTimeoutMs: 0 });

export function getAddress(listener: StreamListener) {
  return { host: limits.host, port: listener.address!.port };
}
