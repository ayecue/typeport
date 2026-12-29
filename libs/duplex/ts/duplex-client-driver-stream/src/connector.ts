import { createConnection, isIP, type Socket } from 'node:net';
import { connect } from 'node:tls';

import type { DialOptions } from './options.js';

export function createConnector({ host, port, signal, tls }: DialOptions): () => Socket {
  if (typeof host !== 'string' || !host.trim()) throw new TypeError('Expected a TCP host');
  if (!Number.isInteger(port) || port < 1 || port > 65535) throw new RangeError('Invalid TCP port');
  signal?.throwIfAborted();
  if (tls !== undefined && (!tls || typeof tls !== 'object' || 'socket' in tls || 'path' in tls || 'signal' in tls))
    throw new TypeError('Expected TLS options for a new TCP connection');

  const secure = tls && { servername: isIP(host) ? undefined : host, ...tls, host, port };

  return () => {
    signal?.throwIfAborted();

    const socket = secure ? connect(secure) : createConnection({ host, port });

    try {
      socket.setNoDelay(true);
      if (!signal) return socket;

      const event = secure ? 'secureConnect' : 'connect';
      const abort = (): void => {
        socket.destroy();
      };

      const detach = (): void => {
        signal.removeEventListener('abort', abort);
        socket.off(event, detach);
        socket.off('close', detach);
      };

      socket.once(event, detach);
      socket.once('close', detach);
      signal.addEventListener('abort', abort, { once: true });
      if (signal.aborted) abort();
    } catch (error) {
      socket.destroy();
      throw error;
    }

    return socket;
  };
}
