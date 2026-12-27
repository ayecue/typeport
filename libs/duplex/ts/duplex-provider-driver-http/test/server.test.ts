import { Downstream } from '@typeport/duplex-transport-http';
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
  it('should reject invalid HTTP server options before listening', async () => {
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
      { downstream: 'mixed' as unknown as Downstream }
    ];

    for (const options of invalid)
      await expect(
        HttpServer.listen({ downstream: Downstream.Stream, configure: serveCalculator, ...options })
      ).rejects.toThrow();
  });

  it('should limit request bodies and transport count', async () => {
    const { server, url } = await startServer(Downstream.Stream, { maxBody: 8, maxTransports: 1 });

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

  it('should refuse and release transports on configuration failure', async () => {
    const transports: Transport[] = [];
    const failure = new Error('configure');
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: Downstream.Stream,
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

  it('should reject async configuration and dispose the late scope', async () => {
    const dispose = vi.fn();
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: Downstream.Stream,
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

  it('should report a rejected async configuration once', async () => {
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: Downstream.Stream,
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

  it.each([false, true])('should report a late disposer failure once with async rejection %s', async (rejects) => {
    const failure = new Error('late cleanup');
    const report = vi.fn(() => true);
    const configure = async () => ({
      dispose() {
        if (rejects) return Promise.reject(failure);
        throw failure;
      }
    });
    const handler = new HttpHandler({
      downstream: Downstream.Stream,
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

  it.each([false, true])('should report a scope disposal failure once with async rejection %s', async (rejects) => {
    const failure = new Error('cleanup');
    const report = vi.fn(() => true);
    const handler = new HttpHandler({
      downstream: Downstream.Stream,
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

  it('should end idle transports and dispose their scopes', async () => {
    const dispose = vi.fn();
    const { server, url } = await startServer(Downstream.Stream, { idleTimeout: 10, configure: () => ({ dispose }) });

    await post(url);
    expect(server.size).toBe(1);
    await vi.waitFor(() => expect(dispose).toHaveBeenCalledTimes(1), 3_000);
    expect(server.size).toBe(0);
  });

  it('should keep streaming transports alive with heartbeats', async () => {
    const { server, url } = await startServer(Downstream.Stream, {
      idleTimeout: 10,
      heartbeat: 20,
      configure: () => {}
    });
    const id = (await post(url)).headers.get('duplex-transport')!;
    const response = await fetch(`${url}/stream`, { headers: { 'duplex-transport': id } });
    const reader = response.body!.getReader();

    await new Promise((resolve) => setTimeout(resolve, 1_200));
    expect((await reader.read()).value![0]).toBe(0);
    expect(server.size).toBe(1);
    await reader.cancel();
    await vi.waitFor(() => expect(server.size).toBe(0), 3_000);
  });

  it('should return an empty body for idle polls', async () => {
    const { url } = await startServer(Downstream.LongPoll, { pollTimeout: 10, configure: () => {} });
    const id = (await post(url)).headers.get('duplex-transport')!;
    const poll = await fetch(url, { headers: { 'duplex-transport': id } });

    expect(poll.status).toBe(204);
    expect(poll.headers.has('content-length')).toBe(false);
  });

  it('should hold posts while transport reads are paused', async () => {
    let transport!: Transport;
    const { url } = await startServer(Downstream.Stream, { configure: (created) => void (transport = created) });
    const id = (await post(url)).headers.get('duplex-transport')!;
    const finish = vi.fn();

    transport.pause();

    const response = post(url, createBody(), { 'duplex-transport': id }).then(finish);

    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(finish).not.toHaveBeenCalled();
    transport.resume();
    await response;
    expect(finish).toHaveBeenCalledTimes(1);
  });

  it('should accept standalone acknowledgements while reads are paused', async () => {
    let transport!: Transport;
    const { url } = await startServer(Downstream.Stream, { configure: (created) => void (transport = created) });
    const id = (await post(url)).headers.get('duplex-transport')!;

    transport.pause();
    expect((await post(url, new Uint8Array(0), { 'duplex-transport': id })).status).toBe(204);
    transport.resume();
  });

  it('should end the transport if the first response never arrives', async () => {
    const dispose = vi.fn();
    const { server, url } = await startServer(Downstream.Stream, {
      configure: (transport) => {
        transport.pause();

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

  it('should disconnect all transports on server close', async () => {
    const dispose = vi.fn();
    const { server, url } = await startServer(Downstream.Events, { configure: () => ({ dispose }) });

    await post(url);
    await Promise.all([server.close(), server.close()]);
    expect(dispose).toHaveBeenCalledTimes(1);
    await expect(post(url)).rejects.toThrow();
  });
});
