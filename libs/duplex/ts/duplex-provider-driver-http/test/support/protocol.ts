import { onTestFinished } from 'vitest';

import type { Downstream } from '../../src/index.js';
import { CalculatorExample } from './example.js';
import { createBody, post as sendPost, startServer } from './server.js';

export const BINARY = 'application/octet-stream';
export const SUFFIXES = Object.freeze({ 'long-poll': '', events: '/events', stream: '/stream' });

export const servers = Object.freeze({
  TypeScript: async (downstream: Downstream, allowOrigin?: string) =>
    (await startServer(downstream, { allowOrigin })).url,
  Rust: async (downstream: Downstream, allowOrigin?: string) => {
    const example = await CalculatorExample.start(downstream, allowOrigin);

    onTestFinished(() => example.stop());

    return example.url;
  }
});

export function post(url: string, headers: Record<string, string> = {}, body = createBody()) {
  return sendPost(url, body, { 'content-type': BINARY, ...headers });
}

export async function open(url: string): Promise<string> {
  return (await post(url, { 'duplex-received': '0' })).headers.get('duplex-transport')!;
}
