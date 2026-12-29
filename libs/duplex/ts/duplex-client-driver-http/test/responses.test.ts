import { describe, expect, it, vi } from 'vitest';
import { Capabilities, ErrorCode } from '@typeport/duplex-core';

import { HttpDriver, Downstream, type HttpOptions } from '../src/index.js';
import { BINARY, createStream, setupRequests as setup, TRANSPORT_ID } from './support/requests.js';

describe('the requests of HttpDriver', () => {
  it('should disable caching only for get and reject all redirects', async () => {
    const { connect, find, close, driver } = setup(Downstream.Stream);

    await connect();

    const post = await find('POST');
    const get = await find('GET');

    expect(post.init).toMatchObject({ redirect: 'error' });
    expect(post.init.cache).toBeUndefined();
    expect(post.headers).toEqual({ 'duplex-received': '0', 'content-type': BINARY });
    expect(get.init).toMatchObject({ redirect: 'error', cache: 'no-store' });
    expect(get.headers).toEqual({ 'duplex-received': '0', 'duplex-transport': TRANSPORT_ID });
    expect(get.url).toBe('https://example.test/duplex/stream?tenant=a');
    expect(driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);
    close();
  });

  it('should reject invalid HTTP client options', () => {
    const create = (options: Partial<HttpOptions>): HttpDriver =>
      new HttpDriver({ url: 'https://example.test', downstream: Downstream.Stream, ...options });

    for (const url of ['ftp://example.test', 'https://user@example.test', 'https://example.test/#a', '/relative'])
      expect(() => create({ url })).toThrow(TypeError);
    expect(() => create({ downstream: 'mixed' as unknown as Downstream })).toThrow(TypeError);
    for (const limit of [0, -1, 1.5]) expect(() => create({ maxRecordBytes: limit })).toThrow(RangeError);
  });

  it('should acknowledge stream records with an empty post', async () => {
    const { connect, find, receiver, close, requests } = setup(Downstream.Stream);
    const { body, controller } = createStream();

    await connect();
    (await find('GET')).respond(200, body, { 'content-type': BINARY });
    controller.enqueue(Uint8Array.of(0, 2, 1, 7, 2, 2));
    controller.enqueue(Uint8Array.of(8));

    const first = await find('POST', 1);

    expect((first.init.body as Uint8Array).byteLength).toBe(0);
    first.respond(204);
    await vi.waitFor(() => {
      const last = requests.at(-1)!;

      last.respond(204);
      expect(last.headers['duplex-received']).toBe('2');
    });
    expect(receiver.receive.mock.calls.map(([batch]) => [...batch])).toEqual([[7], [8]]);
    close();
  });

  it('should abort requests on close and dispose', async () => {
    const { connect, find, driver, receiver } = setup(Downstream.LongPoll);

    await connect();
    driver.dispose();
    expect((await find('GET')).init.signal!.aborted).toBe(true);
    expect(() => driver.open(receiver)).toThrow(TypeError);
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
  });
});

describe('the responses to HttpDriver', () => {
  it('should deduplicate records across overlapping responses', async () => {
    const { connect, find, driver, receiver, close } = setup(Downstream.LongPoll);

    await connect();
    driver.submit(Uint8Array.of(2));
    (await find('POST', 1)).respond(200, Uint8Array.of(2, 1, 7), { 'content-type': BINARY });
    (await find('GET')).respond(200, Uint8Array.of(2, 1, 7, 2, 2, 8), { 'content-type': BINARY });
    await vi.waitFor(() => expect(receiver.receive).toHaveBeenCalledTimes(2));
    expect((await find('GET', 1)).headers['duplex-received']).toBe('2');
    close();
  });

  it.each<[string, number, BodyInit | undefined, string, ErrorCode]>([
    ['a missing content type', 200, Uint8Array.of(2, 1, 7), 'text/plain', ErrorCode.MalformedMessage],
    ['a gap in the sequence', 200, Uint8Array.of(2, 2, 7), BINARY, ErrorCode.MalformedMessage],
    ['an incomplete record', 200, Uint8Array.of(4, 1, 7), BINARY, ErrorCode.MalformedMessage],
    ['a record above the limit', 200, Uint8Array.of(100), BINARY, ErrorCode.MalformedMessage],
    ['status 413', 413, undefined, BINARY, ErrorCode.Overload],
    ['status 404', 404, undefined, BINARY, ErrorCode.ConnectionLoss]
  ])('should disconnect on %s', async (_, status, body, contentType, reason) => {
    const { connect, find, receiver } = setup(Downstream.Stream, { maxRecordBytes: 32 });

    await connect();
    (await find('GET')).respond(status, body, { 'content-type': contentType });
    await vi.waitFor(() => expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(reason));
    expect(receiver.receive).not.toHaveBeenCalled();
  });

  it('should disconnect if the first response lacks a valid transport ID', async () => {
    const { driver, find, receiver, requests } = setup(Downstream.LongPoll);

    driver.submit(Uint8Array.of(1));
    (await find('POST')).respond(204, undefined, { 'duplex-transport': 'first' });
    await vi.waitFor(() => expect(receiver.handleDisconnect).toHaveBeenCalledWith(ErrorCode.ConnectionLoss));
    expect(requests).toHaveLength(1);
  });

  it('should pause between batches in one chunk', async () => {
    const { connect, find, driver, receiver, close } = setup(Downstream.Stream);
    const { body, controller } = createStream();

    receiver.receive.mockImplementation(() => driver.pause());
    await connect();
    (await find('GET')).respond(200, body, { 'content-type': BINARY });
    controller.enqueue(Uint8Array.of(2, 1, 7, 2, 2, 8, 2, 3, 9));
    for (let count = 1; count <= 3; count++) {
      await vi.waitFor(() => expect(receiver.receive).toHaveBeenCalledTimes(count));
      await new Promise((resolve) => setTimeout(resolve, 5));
      expect(receiver.receive).toHaveBeenCalledTimes(count);
      driver.resume();
    }

    close();
  });

  describe.each([
    {
      mode: Downstream.Events,
      contentType: 'text/event-stream',
      heartbeat: ': open\n\n: alive\n\n',
      record: 'id: 1\ndata: Bw==\n\n'
    },
    { mode: Downstream.Stream, contentType: BINARY, heartbeat: Uint8Array.of(0), record: Uint8Array.of(2, 1, 7) }
  ] as const)('$mode', ({ mode, contentType, heartbeat, record }) => {
    it('should end after only heartbeats', async () => {
      const { connect, find, receiver, requests } = setup(mode);

      await connect();
      (await find('GET')).respond(200, heartbeat, { 'content-type': contentType });
      await vi.waitFor(() => expect(receiver.handleEndOfStream).toHaveBeenCalledTimes(1));
      expect(receiver.handleDisconnect).not.toHaveBeenCalled();
      expect(receiver.receive).not.toHaveBeenCalled();
      expect(requests.map(({ method }) => method)).toEqual(['POST', 'GET']);
    });

    it('should reopen after progress and end after a duplicate', async () => {
      const { connect, find, receiver, requests } = setup(mode);

      await connect();
      (await find('GET')).respond(200, record, { 'content-type': contentType });

      const next = await find('GET', 1);

      expect(next.headers).toEqual({ 'duplex-received': '1', 'duplex-transport': TRANSPORT_ID });
      next.respond(200, record, { 'content-type': contentType });
      await vi.waitFor(() => expect(receiver.handleEndOfStream).toHaveBeenCalledTimes(1));
      expect(receiver.handleDisconnect).not.toHaveBeenCalled();
      expect(receiver.receive).toHaveBeenCalledExactlyOnceWith(Uint8Array.of(7));
      expect(requests.filter(({ method }) => method === 'GET')).toHaveLength(2);
    });
  });

  it('should continue long polling without cursor progress', async () => {
    const { connect, find, receiver, close } = setup(Downstream.LongPoll);

    await connect();
    (await find('GET')).respond(204);
    expect((await find('GET', 1)).headers['duplex-received']).toBe('0');
    expect(receiver.handleEndOfStream).not.toHaveBeenCalled();
    close();
  });

  it('should resume streams ended by an intermediary', async () => {
    const { connect, find, receiver, close } = setup(Downstream.Stream);

    await connect();
    (await find('GET')).respond(200, Uint8Array.of(2, 1, 7), { 'content-type': BINARY });

    const next = await find('GET', 1);

    expect(next.headers['duplex-received']).toBe('1');
    next.respond(404);
    await vi.waitFor(() => expect(receiver.handleEndOfStream).toHaveBeenCalledTimes(1));
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
    close();
  });
});
