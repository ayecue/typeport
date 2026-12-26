import { describe, expect, it, vi } from 'vitest';
import { Capabilities, ErrorCode } from '@typeport/duplex-core';

import { HttpDriver, type Downstream, type HttpOptions } from '../src/index.js';
import { BINARY, createStream, setupRequests as setup, TRANSPORT_ID } from './support/requests.js';

describe('the requests of HttpDriver', () => {
  it('should_disable_caching_only_for_get_and_reject_all_redirects', async () => {
    const { connect, find, close, driver } = setup('stream');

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

  it('should_reject_invalid_http_client_options', () => {
    const create = (options: Partial<HttpOptions>): HttpDriver =>
      new HttpDriver({ url: 'https://example.test', downstream: 'stream', ...options });

    for (const url of ['ftp://example.test', 'https://user@example.test', 'https://example.test/#a', '/relative'])
      expect(() => create({ url })).toThrow(TypeError);
    expect(() => create({ downstream: 'mixed' as Downstream })).toThrow(TypeError);
    for (const limit of [0, -1, 1.5]) expect(() => create({ maxRecordBytes: limit })).toThrow(RangeError);
  });

  it('should_acknowledge_stream_records_with_an_empty_post', async () => {
    const { connect, find, receiver, close, requests } = setup('stream');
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

  it('should_abort_requests_on_close_and_dispose', async () => {
    const { connect, find, driver, receiver } = setup('long-poll');

    await connect();
    driver.dispose();
    expect((await find('GET')).init.signal!.aborted).toBe(true);
    expect(() => driver.open(receiver)).toThrow(TypeError);
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
  });
});

describe('the responses to HttpDriver', () => {
  it('should_deduplicate_records_across_overlapping_responses', async () => {
    const { connect, find, driver, receiver, close } = setup('long-poll');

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
  ])('should_disconnect_on_%s', async (_, status, body, contentType, reason) => {
    const { connect, find, receiver } = setup('stream', { maxRecordBytes: 32 });

    await connect();
    (await find('GET')).respond(status, body, { 'content-type': contentType });
    await vi.waitFor(() => expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(reason));
    expect(receiver.receive).not.toHaveBeenCalled();
  });

  it('should_disconnect_if_the_first_response_lacks_a_valid_transport_id', async () => {
    const { driver, find, receiver, requests } = setup('long-poll');

    driver.submit(Uint8Array.of(1));
    (await find('POST')).respond(204, undefined, { 'duplex-transport': 'first' });
    await vi.waitFor(() => expect(receiver.handleDisconnect).toHaveBeenCalledWith(ErrorCode.ConnectionLoss));
    expect(requests).toHaveLength(1);
  });

  it('should_pause_between_batches_in_one_chunk', async () => {
    const { connect, find, driver, receiver, close } = setup('stream');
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
      mode: 'events',
      contentType: 'text/event-stream',
      heartbeat: ': open\n\n: alive\n\n',
      record: 'id: 1\ndata: Bw==\n\n'
    },
    { mode: 'stream', contentType: BINARY, heartbeat: Uint8Array.of(0), record: Uint8Array.of(2, 1, 7) }
  ] as const)('$mode', ({ mode, contentType, heartbeat, record }) => {
    it('should_end_after_only_heartbeats', async () => {
      const { connect, find, receiver, requests } = setup(mode);

      await connect();
      (await find('GET')).respond(200, heartbeat, { 'content-type': contentType });
      await vi.waitFor(() => expect(receiver.handleEndOfStream).toHaveBeenCalledTimes(1));
      expect(receiver.handleDisconnect).not.toHaveBeenCalled();
      expect(receiver.receive).not.toHaveBeenCalled();
      expect(requests.map(({ method }) => method)).toEqual(['POST', 'GET']);
    });

    it('should_reopen_after_progress_and_end_after_a_duplicate', async () => {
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

  it('should_continue_long_polling_without_cursor_progress', async () => {
    const { connect, find, receiver, close } = setup('long-poll');

    await connect();
    (await find('GET')).respond(204);
    expect((await find('GET', 1)).headers['duplex-received']).toBe('0');
    expect(receiver.handleEndOfStream).not.toHaveBeenCalled();
    close();
  });

  it('should_resume_streams_ended_by_an_intermediary', async () => {
    const { connect, find, receiver, close } = setup('stream');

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
