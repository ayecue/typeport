import { onTestFinished } from 'vitest';

import { HttpServer, Downstream, type HttpOptions } from '../../src/index.js';
import { serveCalculator } from './calculator.js';

export const DOWNSTREAMS: readonly Downstream[] = [Downstream.LongPoll, Downstream.Events, Downstream.Stream];

export async function startServer(
  downstream: Downstream,
  options: Partial<HttpOptions> = {}
): Promise<{ server: HttpServer; url: string }> {
  const server = await HttpServer.listen({ downstream, configure: serveCalculator, ...options });

  onTestFinished(() => server.close());

  return { server, url: `http://127.0.0.1:${server.address.port}${options.path ?? '/duplex'}` };
}

/** A complete record containing no valid batch, which a transport ignores. */
export function createBody() {
  return Uint8Array.of(2, 1, 0);
}

export function post(url: string, body = createBody(), headers: Record<string, string> = {}) {
  return fetch(url, { method: 'POST', body, headers });
}
