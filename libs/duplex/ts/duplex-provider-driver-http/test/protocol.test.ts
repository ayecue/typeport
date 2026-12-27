import { Downstream } from '@typeport/duplex-transport-http';
import { beforeAll, describe, expect, it } from 'vitest';

import { BUILD_TIMEOUT, CalculatorExample } from './support/example.js';
import { BINARY, open, post, servers, SUFFIXES } from './support/protocol.js';
import { createBody, DOWNSTREAMS } from './support/server.js';

beforeAll(() => CalculatorExample.build(), BUILD_TIMEOUT);

describe.each(Object.keys(servers) as (keyof typeof servers)[])('the requests to the %s provider', (language) => {
  it.each(DOWNSTREAMS)('should match error status codes across providers with %s downstream', async (downstream) => {
    const url = await servers[language](downstream);
    const downstreamUrl = url + SUFFIXES[downstream];
    const id = await open(url);
    const status = async (response: Promise<Response>): Promise<number> => (await response).status;
    const get = (headers: Record<string, string>) => status(fetch(downstreamUrl, { headers }));

    expect(id).toMatch(/^[0-9a-f]{32}$/);
    expect(await status(post(url, {}, new Uint8Array(0)))).toBe(400);
    expect(await status(post(url, {}, Uint8Array.of(0)))).toBe(400);
    expect(await status(post(url, {}, Uint8Array.of(5, 1)))).toBe(400);
    expect(await status(post(url, { 'duplex-received': '1' }))).toBe(400);
    expect(await status(post(url, { 'duplex-transport': 'abc' }))).toBe(400);
    expect(await status(post(url, { 'duplex-transport': 'f'.repeat(32) }))).toBe(404);
    expect(await status(post(url, { 'duplex-transport': id, 'duplex-received': '99' }))).toBe(400);
    expect(await status(post(url, { 'duplex-transport': id }, Uint8Array.of(0)))).toBe(400);
    expect(await get({})).toBe(400);
    expect(await get({ 'duplex-transport': 'f'.repeat(32) })).toBe(404);
    expect(await get({ 'duplex-transport': id, 'duplex-received': '99' })).toBe(400);
    expect(await status(fetch(`${url}/other`, { headers: { 'duplex-transport': id } }))).toBe(404);
    expect(await status(fetch(url, { method: 'PUT', body: createBody() }))).toBe(404);
  });

  it.each(DOWNSTREAMS)('should repeat unacknowledged records with %s downstream', async (downstream) => {
    const url = await servers[language](downstream);
    const id = await open(url);
    const read = async (): Promise<{ first: string; response: Response }> => {
      const controller = new AbortController();
      const headers = { 'duplex-transport': id };

      // The initial POST can already have taken the first records from the polls.
      const response =
        downstream === Downstream.LongPoll
          ? await post(url, headers, new Uint8Array(0))
          : await fetch(url + SUFFIXES[downstream], { headers, signal: controller.signal });
      const reader = response.body!.getReader();
      let first = new TextDecoder('latin1').decode((await reader.read()).value).replace(': open\n\n', '');

      if (first === '') first = new TextDecoder('latin1').decode((await reader.read()).value);
      controller.abort();

      return { first, response };
    };

    const { first, response } = await read();
    const repeated = await read();

    expect(response.headers.get('content-type')).toBe(downstream === Downstream.Events ? 'text/event-stream' : BINARY);
    expect(response.headers.get('cache-control')).toBe(
      {
        [Downstream.LongPoll]: 'no-store, no-transform',
        [Downstream.Events]: 'no-cache',
        [Downstream.Stream]: 'no-cache, no-transform'
      }[downstream]
    );
    expect(repeated.first).toEqual(first);
    if (downstream === Downstream.Events) expect(first).toMatch(/^id: 1\ndata: [A-Za-z0-9+/]+=*\n\n/);
    else expect(first.charCodeAt(1)).toBe(1);
  });

  it('should answer preflight and expose the transport only to the allowed origin', async () => {
    const url = await servers[language](Downstream.Stream, 'https://app.test');
    const preflight = await fetch(url, { method: 'OPTIONS' });
    const opened = await post(url);
    const refused = await post(url, {}, new Uint8Array(0));
    const closed = await fetch(await servers[language](Downstream.Stream), { method: 'OPTIONS' });

    expect(preflight.status).toBe(204);
    expect(Object.fromEntries(preflight.headers)).toMatchObject({
      'access-control-allow-origin': 'https://app.test',
      'access-control-allow-headers': 'duplex-transport, duplex-received, content-type',
      'access-control-allow-methods': 'GET, POST, OPTIONS',
      'access-control-max-age': '600'
    });
    expect(opened.headers.get('access-control-expose-headers')).toBe('duplex-transport');
    expect(refused.headers.get('access-control-allow-origin')).toBe('https://app.test');
    expect(refused.headers.has('access-control-expose-headers')).toBe(false);
    expect(closed.headers.has('access-control-allow-origin')).toBe(false);
  });
});
