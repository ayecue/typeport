import { expect, vi } from 'vitest';
import type { Receiver } from '@typeport/duplex-transport';

import { HttpDriver, Downstream, type HttpOptions } from '../../src/index.js';

export const TRANSPORT_ID = '0123456789abcdef0123456789abcdef';
export const BINARY = 'application/octet-stream';

export function setupPosts(maxPostBytes = 6) {
  const posts: { body: Uint8Array; resolve: (response: Response) => void }[] = [];
  const driver = new HttpDriver({
    url: 'https://example.test',
    downstream: Downstream.LongPoll,
    maxPostBytes,
    fetch: (_url, init) =>
      new Promise<Response>((resolve) => {
        if (init?.method !== 'POST') return;
        posts.push({ body: init.body as Uint8Array, resolve });
      })
  });
  const receiver = {
    receive: vi.fn<Receiver['receive']>(),
    handleDisconnect: vi.fn<Receiver['handleDisconnect']>(),
    resumeWrites: vi.fn<() => void>(),
    completeWrite: vi.fn<(sequence: number) => void>()
  };
  const close = driver.open(receiver);

  return { driver, posts, receiver, close };
}

export function acknowledge(): Response {
  return new Response(null, { status: 204, headers: { 'duplex-transport': TRANSPORT_ID } });
}

interface Request {
  readonly url: string;
  readonly method: string;
  readonly init: RequestInit;
  readonly headers: Record<string, string>;
  respond(status: number, body?: BodyInit, headers?: Record<string, string>): void;
}

export function setupRequests(downstream: Downstream, options: Partial<HttpOptions> = {}) {
  const requests: Request[] = [];
  const driver = new HttpDriver({
    url: 'https://example.test/duplex?tenant=a',
    downstream,
    fetch: (url, init = {}) =>
      new Promise<Response>((resolve, reject) => {
        init.signal!.addEventListener('abort', () => reject(init.signal!.reason));
        requests.push({
          url: String(url),
          method: init.method ?? 'GET',
          init,
          headers: init.headers as Record<string, string>,
          respond: (status, body, headers) => resolve(new Response(body, { status, headers }))
        });
      }),
    ...options
  });
  const receiver = {
    receive: vi.fn<Receiver['receive']>(),
    handleDisconnect: vi.fn<Receiver['handleDisconnect']>(),
    handleEndOfStream: vi.fn<() => void>(),
    resumeWrites: vi.fn<() => void>()
  };
  const close = driver.open(receiver);
  const find = (method: string, index = 0): Promise<Request> =>
    vi.waitFor(() => {
      const request = requests.filter((candidate) => candidate.method === method)[index];

      expect(request).toBeDefined();

      return request!;
    });
  const connect = async (): Promise<void> => {
    driver.submit(Uint8Array.of(1));
    (await find('POST')).respond(204, undefined, { 'duplex-transport': TRANSPORT_ID });
    await find('GET');
  };

  return { driver, requests, receiver, close, find, connect };
}

export function createStream(): {
  body: ReadableStream<Uint8Array>;
  controller: ReadableStreamDefaultController<Uint8Array>;
} {
  let controller!: ReadableStreamDefaultController<Uint8Array>;
  const body = new ReadableStream<Uint8Array>({ start: (created) => void (controller = created) });

  return { body, controller };
}
