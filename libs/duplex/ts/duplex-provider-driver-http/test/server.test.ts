import { once } from 'node:events';
import { createServer } from 'node:http';
import { connect, type AddressInfo } from 'node:net';

import { describe, expect, it, vi } from 'vitest';
import { Transport } from '@typeport/duplex-transport';
import { handleError } from '@typeport/handle-error';

import { HttpHandler, HttpServer, type HttpOptions } from '../src/index.js';
import { serveCalculator } from './support/calculator.js';
import { createBody, post, startServer } from './support/server.js';

describe('HttpServer', () => {
  it('should_reject_invalid_http_server_options_before_listening', async () => {
    const invalid: Partial<HttpOptions>[] = [
      { path: 'duplex' },
      { path: '/a?b' },
      { path: '/a b' },
      { heartbeat: 0 },
      { idleTimeout: Number.NaN },
      { allowOrigin: 'a\nb' },
      { maxBody: 0 },
      { maxBacklog: 1.5 },
      { preflightMaxAge: -1 },
      { downstream: 'mixed' as 'stream' }
    ];

    for (const options of invalid)
      await expect(
        HttpServer.listen({ downstream: 'stream', configure: serveCalculator, ...options })
      ).rejects.toThrow();
  });

  it('should_limit_request_bodies_and_transport_count', async () => {
    const { server, url } = await startServer('stream', { maxBody: 8, maxTransports: 1 });

    expect((await post(url, new Uint8Array(9))).status).toBe(413);
    expect(server.size).toBe(0);

    const chunked = await fetch(url, {
      method: 'POST',
      duplex: 'half',
      body: new ReadableStream({
        start: (controller) => {
          for (let count = 0; count < 3; count++) controller.enqueue(new Uint8Array(4));
          controller.close();
        }
      })
    } as RequestInit);

    expect(chunked.status).toBe(413);
    expect((await post(url)).status).toBe(204);
    expect((await post(url)).status).toBe(503);
    expect(server.size).toBe(1);
  });

  it('should_refuse_and_release_transports_on_configuration_failure', async () => {
    const transports: Transport[] = [];
    const failure = new Error('configure');
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: 'stream',
      configure: (transport) => {
        transports.push(transport);
        serveCalculator(transport);
        throw failure;
      }
    });

    handleError.add(handler, report);

    const server = createServer(handler.handle).listen(0, '127.0.0.1');

    await once(server, 'listening');

    const response = await post(`http://127.0.0.1:${(server.address() as AddressInfo).port}/duplex`);

    expect(response.status).toBe(503);
    expect(report).toHaveBeenCalledWith(failure);
    expect(transports[0]!.endReason).toBeDefined();
    expect(handler.size).toBe(0);
    server.close();
    server.closeAllConnections();
  });

  it('should_reject_async_configuration_and_dispose_the_late_scope', async () => {
    const dispose = vi.fn();
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: 'stream',
      configure: (async () => ({ dispose })) as unknown as HttpOptions['configure']
    });

    handleError.add(handler, report);

    const server = createServer(handler.handle).listen(0, '127.0.0.1');

    await once(server, 'listening');

    const response = await post(`http://127.0.0.1:${(server.address() as AddressInfo).port}/duplex`);

    expect(response.status).toBe(503);
    expect(report).toHaveBeenCalledWith(expect.any(TypeError));
    expect(dispose).toHaveBeenCalledTimes(1);
    expect(handler.size).toBe(0);
    server.close();
    server.closeAllConnections();
  });

  it('should_report_a_rejected_async_configuration_once', async () => {
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: 'stream',
      configure: (() => Promise.reject(new Error('late'))) as unknown as HttpOptions['configure']
    });

    handleError.add(handler, report);

    const server = createServer(handler.handle).listen(0, '127.0.0.1');

    await once(server, 'listening');

    const response = await post(`http://127.0.0.1:${(server.address() as AddressInfo).port}/duplex`);

    expect(response.status).toBe(503);
    expect(report).toHaveBeenCalledExactlyOnceWith(expect.any(TypeError));
    expect(handler.size).toBe(0);
    server.close();
    server.closeAllConnections();
  });

  it.each([false, true])('should_report_a_late_disposer_failure_once_with_async_rejection_%s', async (rejects) => {
    const failure = new Error('late cleanup');
    const report = vi.fn(() => true);
    const configure = async () => ({
      dispose() {
        if (rejects) return Promise.reject(failure);
        throw failure;
      }
    });
    const handler = new HttpHandler({
      downstream: 'stream',
      configure: configure as unknown as HttpOptions['configure']
    });

    handleError.add(handler, report);

    const server = createServer(handler.handle).listen(0, '127.0.0.1');

    await once(server, 'listening');

    const response = await post(`http://127.0.0.1:${(server.address() as AddressInfo).port}/duplex`);

    expect(response.status).toBe(503);
    expect(report.mock.calls).toEqual([[expect.any(TypeError)], [failure]]);
    expect(handler.size).toBe(0);
    server.close();
    server.closeAllConnections();
  });

  it.each([false, true])('should_report_a_scope_disposal_failure_once_with_async_rejection_%s', async (rejects) => {
    const failure = new Error('cleanup');
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: 'stream',
      configure: () => ({
        dispose() {
          if (rejects) return Promise.reject(failure);
          throw failure;
        }
      })
    });

    handleError.add(handler, report);

    const server = createServer(handler.handle).listen(0, '127.0.0.1');

    await once(server, 'listening');

    const response = await post(`http://127.0.0.1:${(server.address() as AddressInfo).port}/duplex`);

    expect(response.status).toBe(204);
    expect(report).not.toHaveBeenCalled();
    handler.close();
    await new Promise((resolve) => setImmediate(resolve));
    expect(report).toHaveBeenCalledExactlyOnceWith(failure);
    expect(handler.size).toBe(0);
    server.close();
    server.closeAllConnections();
  });

  it('should_end_idle_transports_and_dispose_their_scopes', async () => {
    const dispose = vi.fn();
    const { server, url } = await startServer('stream', { idleTimeout: 10, configure: () => ({ dispose }) });

    await post(url);
    expect(server.size).toBe(1);
    await vi.waitFor(() => expect(dispose).toHaveBeenCalledTimes(1), 3_000);
    expect(server.size).toBe(0);
  });

  it('should_keep_streaming_transports_alive_with_heartbeats', async () => {
    const { server, url } = await startServer('stream', { idleTimeout: 10, heartbeat: 20, configure: () => {} });
    const id = (await post(url)).headers.get('duplex-transport')!;
    const response = await fetch(`${url}/stream`, { headers: { 'duplex-transport': id } });
    const reader = response.body!.getReader();

    await new Promise((resolve) => setTimeout(resolve, 1_200));
    expect((await reader.read()).value![0]).toBe(0);
    expect(server.size).toBe(1);
    await reader.cancel();
    await vi.waitFor(() => expect(server.size).toBe(0), 3_000);
  });

  it('should_return_an_empty_body_for_idle_polls', async () => {
    const { url } = await startServer('long-poll', { pollTimeout: 10, configure: () => {} });
    const id = (await post(url)).headers.get('duplex-transport')!;
    const poll = await fetch(url, { headers: { 'duplex-transport': id } });

    expect(poll.status).toBe(204);
    expect(poll.headers.has('content-length')).toBe(false);
  });

  it('should_hold_posts_while_transport_reads_are_paused', async () => {
    let transport!: Transport;
    const { url } = await startServer('stream', { configure: (created) => void (transport = created) });
    const id = (await post(url)).headers.get('duplex-transport')!;
    const finish = vi.fn();

    transport.pauseReading();

    const response = post(url, createBody(), { 'duplex-transport': id }).then(finish);

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(finish).not.toHaveBeenCalled();
    transport.resumeReading();
    await response;
    expect(finish).toHaveBeenCalledTimes(1);
  });

  it('should_accept_standalone_acknowledgements_while_reads_are_paused', async () => {
    let transport!: Transport;
    const { url } = await startServer('stream', { configure: (created) => void (transport = created) });
    const id = (await post(url)).headers.get('duplex-transport')!;

    transport.pauseReading();
    expect((await post(url, new Uint8Array(0), { 'duplex-transport': id })).status).toBe(204);
    transport.resumeReading();
  });

  it('should_end_the_transport_if_the_first_response_never_arrives', async () => {
    const dispose = vi.fn();
    const { server, url } = await startServer('stream', {
      configure: (transport) => {
        transport.pauseReading();

        return { dispose };
      }
    });
    const socket = connect(server.address.port, '127.0.0.1');

    socket.write(`POST ${new URL(url).pathname} HTTP/1.1\r\nhost: a\r\ncontent-length: 3\r\n\r\n`);
    socket.write(createBody());
    await vi.waitFor(() => expect(server.size).toBe(1));
    socket.destroy();
    await vi.waitFor(() => expect(dispose).toHaveBeenCalledTimes(1));
    expect(server.size).toBe(0);
  });

  it('should_disconnect_all_transports_on_server_close', async () => {
    const dispose = vi.fn();
    const { server, url } = await startServer('events', { configure: () => ({ dispose }) });

    await post(url);
    await Promise.all([server.close(), server.close()]);
    expect(dispose).toHaveBeenCalledTimes(1);
    await expect(post(url)).rejects.toThrow();
  });
});
