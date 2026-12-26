import { once } from 'node:events';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';

import { describe, expect, it, onTestFinished, vi } from 'vitest';
import { WebSocket, WebSocketServer } from 'ws';
import { WebSocketConnector, webSocketClientAttachment } from '@typeport/duplex-client-driver-websocket';
import { Capabilities, CORE, ErrorCode } from '@typeport/duplex-core';
import { WriteCompletion, type Transport } from '@typeport/duplex-transport';
import { Security, SecurityRole } from '@typeport/duplex-security';
import { WebSocketDriver } from '@typeport/duplex-transport-websocket';

import { BrowserSession } from '../../duplex-client-driver-websocket/test/support/browser.js';
import { Add, UserChannel } from '../../duplex-channel/test/calculator.client.generated.js';
import { CalculatorChannel } from '../../duplex-channel/test/calculator.provider.generated.js';
import {
  WebSocketListener,
  WebSocketProvider,
  webSocketProviderAttachment,
  type WebSocketListenerOptions
} from '../src/index.js';
import {
  Calculator,
  captureErrors,
  connectSocket,
  getRejection,
  limits,
  listen,
  options,
  origin
} from './support/listener.js';

describe('WebSocketListener', () => {
  it('should_serve_a_browser_client_from_an_allowed_origin', async () => {
    const session = new BrowserSession();

    try {
      await session.start();

      const { url } = await listen({
        origin: session.origin,
        configure(transport) {
          const calculator = new CalculatorChannel(transport, { healthCheck: false, routers: [new Calculator()] });

          return { dispose: () => calculator.close() };
        }
      });

      expect(await session.addInPage(url)).toBe(42n);
    } finally {
      await session.close();
    }
  });

  it('should_cancel_a_pending_bind_and_reject_repeated_listen', async () => {
    const listener = new WebSocketListener(options);
    const binding = listener.listen(0, '127.0.0.1');

    listener.dispose();
    await expect(binding).rejects.toThrow('disposed');
    await expect(listener.listen(0, '127.0.0.1')).rejects.toThrow('disposed');
  });

  it('should_require_valid_host_limits_and_policy', () => {
    for (const change of [
      { maxPayload: undefined },
      { maxPendingBytes: undefined },
      { maxPayload: 2 ** 31 },
      { maxPendingBytes: -1 },
      { maxConnections: 0 },
      { maxConnections: Infinity },
      { origin: 'https://app.example/path' },
      { path: 'duplex' }
    ])
      expect(() => new WebSocketListener({ ...options, ...change } as WebSocketListenerOptions)).toThrow();
  });

  it('should_validate_path_origin_and_connection_limit_before_configuration', async () => {
    const dispose = vi.fn();
    const configure = vi.fn(() => ({ dispose }));
    const { listener, url } = await listen({ configure });

    expect(await getRejection(`${url}/other`)).toBe(404);
    expect(await getRejection(url, 'https://other.example')).toBe(403);
    expect(configure).not.toHaveBeenCalled();

    const socket = new WebSocket(`${url}?test`, { origin });

    await once(socket, 'open');
    expect(await getRejection(url)).toBe(503);
    expect(configure).toHaveBeenCalledOnce();

    const closed = once(socket, 'close');

    listener.dispose();
    listener.dispose();
    await closed;
    expect(dispose).toHaveBeenCalledOnce();
  });

  it.each([false, true])('should_exchange_messages_with_native_completion_%s', async (native) => {
    const dispose = vi.fn();
    let provider: Transport | undefined;
    const { url } = await listen({
      configure(transport) {
        provider = transport;

        const calculator = new CalculatorChannel(transport, { healthCheck: false, routers: [new Calculator()] });

        return {
          dispose() {
            calculator.close();
            dispose();
          }
        };
      }
    });
    const owner = native ? WebSocketConnector.connect({ url, WebSocket }) : WebSocketConnector.connect({ url });

    onTestFinished(() => owner.dispose());

    const user = new UserChannel(owner.transport, { healthCheck: false });

    owner.start();
    expect(await user.send(new Add({ a: 10n, b: 32n }))).toBe(42n);
    expect(owner.transport.driver.writeCompletion).toBe(native ? WriteCompletion.Tracked : WriteCompletion.Untracked);
    expect(owner.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);
    expect(provider!.driver.capabilities).toBe(Capabilities.PROVIDER | Capabilities.PERSISTENT);
    expect(provider!.driver.writeCompletion).toBe(WriteCompletion.Tracked);
    await provider!.drain();
    if (native) await owner.transport.drain();
    user.close();
    owner.dispose();
    await vi.waitFor(() => expect(dispose).toHaveBeenCalledOnce());
  });

  it('should_enforce_a_fragmented_message_limit_and_keep_serving_the_external_host', async () => {
    const server = createServer();
    let provider: Transport | undefined;
    const listener = new WebSocketListener({
      ...options,
      maxPayload: 4,
      configure(transport) {
        provider = transport;

        return { dispose() {} };
      }
    });

    server.on('upgrade', listener.handleUpgrade);
    onTestFinished(() => void server.close());
    onTestFinished(() => listener.dispose());
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');

    const url = `ws://127.0.0.1:${(server.address() as AddressInfo).port}/duplex`;
    const socket = new WebSocket(url);

    await once(socket, 'open');
    socket.send('text');
    socket.send(Buffer.of(1, 2), { fin: false });
    socket.send(Buffer.of(3, 4, 5), { fin: true });
    await once(socket, 'close');
    expect(provider!.endReason).toBe(ErrorCode.Overload);
    listener.dispose();
    expect(await getRejection(url)).toBe(503);
  });

  it('should_dispose_partial_configuration_and_reuse_the_slot', async () => {
    const failure = new Error('registration failed');
    const onError = vi.fn();
    const dispose = vi.fn();
    let partial: Transport | undefined;
    const { url } = await listen({
      onError,
      configure(transport) {
        if (partial) return { dispose };
        partial = transport;
        new CalculatorChannel(transport, { healthCheck: false });
        throw failure;
      }
    });
    const first = new WebSocket(url);

    await once(first, 'close');
    expect(onError).toHaveBeenCalledExactlyOnceWith(failure);
    expect(partial!.endReason).toBeDefined();

    const next = new WebSocket(url);

    await once(next, 'open');
    next.close();
    await vi.waitFor(() => expect(dispose).toHaveBeenCalledOnce());
  });

  it('should_release_a_scope_returned_after_reentrant_shutdown', async () => {
    const dispose = vi.fn();
    const { listener, url } = await listen({
      configure() {
        listener.dispose();

        return { dispose };
      }
    });
    const socket = new WebSocket(url);

    await once(socket, 'close');
    expect(dispose).toHaveBeenCalledOnce();
  });

  it('should_reject_an_async_factory_and_release_late_handles', async () => {
    const dispose = vi.fn();
    const onError = vi.fn();
    const configure = async () => ({ dispose });
    const { url } = await listen({ configure: configure as unknown as WebSocketListenerOptions['configure'], onError });
    const socket = new WebSocket(url);

    await once(socket, 'close');
    expect(onError).toHaveBeenCalledExactlyOnceWith(expect.any(TypeError));
    expect(dispose).toHaveBeenCalledOnce();
  });

  it('should_adopt_an_accepted_socket_once_and_track_mixed_output_on_the_other_end', async () => {
    const server = new WebSocketServer({ port: 0, host: '127.0.0.1', maxPayload: limits.maxPayload });

    onTestFinished(() => void server.close());
    await once(server, 'listening');

    const url = `ws://127.0.0.1:${(server.address() as AddressInfo).port}`;
    const socket = new WebSocket(url);
    const [accepted] = (await once(server, 'connection')) as [WebSocket];
    const owner = WebSocketProvider.adopt(accepted, limits);

    onTestFinished(() => owner.dispose());
    expect(accepted.isPaused).toBe(true);
    expect(() => WebSocketConnector.adopt(accepted)).toThrow();
    owner.start();
    expect(accepted.isPaused).toBe(false);

    const driver = new WebSocketDriver(socket, [webSocketClientAttachment, webSocketProviderAttachment]);
    const receiver = { receive: vi.fn(), completeWrite: vi.fn(), handleDisconnect: vi.fn() };

    onTestFinished(() => driver.dispose());
    driver.open(receiver);
    if (socket.readyState !== socket.OPEN) await once(socket, 'open');
    expect(driver.capabilities).toBe(Capabilities.ALL);
    accepted.send('ignored');
    accepted.send(Buffer.of(1, 2), { fin: false });
    accepted.send(Buffer.of(3), { fin: true });
    await vi.waitFor(() => expect(receiver.receive).toHaveBeenCalledExactlyOnceWith(Uint8Array.of(1, 2, 3)));
    driver.submit(Uint8Array.of(0), 42);
    await vi.waitFor(() => expect(receiver.completeWrite).toHaveBeenCalledExactlyOnceWith(42));
  });

  it('should_secure_both_ends_with_a_snapshot_of_the_transport_options', async () => {
    let provider: Transport | undefined;
    const transport = { security: new Security({ role: SecurityRole.Responder }) };
    const settings = {
      ...options,
      transport,
      configure(connected: Transport) {
        provider = connected;

        const calculator = new CalculatorChannel(connected, { healthCheck: false, routers: [new Calculator()] });

        return { dispose: () => calculator.close() };
      }
    };
    const listener = new WebSocketListener(settings);

    onTestFinished(() => listener.dispose());
    Reflect.deleteProperty(transport, 'security');
    settings.configure = () => {
      throw new Error('replaced');
    };

    const { port } = await listener.listen(0, '127.0.0.1');
    const url = `ws://127.0.0.1:${port}/duplex`;
    const owner = WebSocketConnector.connect({
      url,
      WebSocket,
      transport: { security: new Security({ role: SecurityRole.Initiator }) }
    });

    onTestFinished(() => owner.dispose());

    const user = new UserChannel(owner.transport, { healthCheck: false });

    owner.start();
    expect(await user.send(new Add({ a: 10n, b: 32n }))).toBe(42n);

    owner.dispose();
    await vi.waitFor(() => expect(provider!.endReason).toBeDefined());

    const socket = await connectSocket(url);

    // The header of a handshake batch, followed by an invalid handshake message.
    socket.send(Buffer.of(CORE.major, 0, 1));
    await once(socket, 'close');
    expect(provider!.endReason).toBe(ErrorCode.Insecure);
  });

  it('should_reject_misplaced_provider_options', () => {
    const security = new Security({ role: SecurityRole.Responder });
    const Listener = WebSocketListener as unknown as new (...values: unknown[]) => WebSocketListener;
    const adopt = WebSocketProvider.adopt as (...values: unknown[]) => unknown;
    const socket = { readyState: 1, OPEN: 1, pause() {}, resume() {}, terminate: vi.fn() };

    // @ts-expect-error Transport options belong in options.transport.
    expect(() => new WebSocketListener({ ...options, security })).toThrow(TypeError);
    expect(() => new Listener({ ...options, transport: { maxPayload: 1 } })).toThrow(TypeError);
    expect(() => new Listener(options, { security })).toThrow(TypeError);
    expect(() => adopt(socket, { ...limits, security })).toThrow(TypeError);
    expect(() => adopt(socket, limits, { security })).toThrow(TypeError);
    expect(socket.terminate).not.toHaveBeenCalled();
  });

  it.each([false, true])('should_suspend_reads_only_when_supported_with_native_socket_%s', async (native) => {
    const server = new WebSocketServer({ port: 0, host: '127.0.0.1' });

    onTestFinished(() => void server.close());
    server.on('connection', (accepted) => {
      for (const byte of [1, 2, 3]) accepted.send(Buffer.of(byte));
      accepted.close(1000);
    });
    await once(server, 'listening');

    const url = `ws://127.0.0.1:${(server.address() as AddressInfo).port}`;
    const createSocket = native ? () => new WebSocket(url) : () => new globalThis.WebSocket(url);
    const driver = new WebSocketDriver({ native, createSocket }, [webSocketClientAttachment]);
    const events: unknown[] = [];

    onTestFinished(() => driver.dispose());
    driver.pause();
    driver.open({
      receive: (batch) => events.push(batch[0]),
      handleEndOfStream: () => events.push('end'),
      handleDisconnect: (reason) => events.push(reason)
    });
    if (native) {
      await new Promise((resolve) => setTimeout(resolve, 50));
      expect(events).toEqual([]);
      driver.resume();
    }

    await vi.waitFor(() => expect(events).toEqual([1, 2, 3, 'end']));
    driver.resume();
    expect(events).toEqual([1, 2, 3, 'end']);
  });

  it('should_dispose_every_connection_when_scopes_and_the_error_callback_throw', async () => {
    const transports: Transport[] = [];
    const failures = [new Error('first scope'), new Error('second scope')];
    const callbackFailure = new Error('callback');
    const onError = vi.fn(() => {
      throw callbackFailure;
    });
    const { listener, url } = await listen({
      maxConnections: 2,
      onError,
      configure(transport) {
        const failure = failures[transports.length];

        transports.push(transport);

        return {
          dispose() {
            throw failure;
          }
        };
      }
    });
    const errors = captureErrors(listener);
    const sockets = [await connectSocket(url), await connectSocket(url)];
    const closed = sockets.map((socket) => once(socket, 'close'));

    expect(() => listener.dispose()).not.toThrow();
    await Promise.all(closed);
    expect(transports.map(({ endReason }) => endReason)).toEqual([ErrorCode.ClosedChannel, ErrorCode.ClosedChannel]);
    expect(onError.mock.calls).toEqual(failures.map((failure) => [failure]));
    expect(errors).toEqual([callbackFailure, callbackFailure]);
  });

  it('should_report_the_startup_error_before_a_cleanup_error_and_reuse_the_slot', async () => {
    const startFailure = new Error('start');
    const cleanupFailure = new Error('cleanup');
    const onError = vi.fn(async () => {
      throw startFailure;
    });
    const { listener, url } = await listen({
      onError,
      configure: () => ({
        dispose() {
          throw cleanupFailure;
        }
      })
    });
    const errors = captureErrors(listener);
    const open = vi.spyOn(WebSocketDriver.prototype, 'open').mockImplementationOnce(() => {
      throw startFailure;
    });

    try {
      await once(new WebSocket(url), 'close');
    } finally {
      open.mockRestore();
    }

    expect(onError.mock.calls).toEqual([[startFailure], [cleanupFailure]]);
    expect(errors).toEqual([startFailure, startFailure]);

    const next = await connectSocket(url);

    next.close();
    await vi.waitFor(() => expect(onError).toHaveBeenCalledTimes(3));
  });

  it('should_report_an_asynchronous_cleanup_rejection_once', async () => {
    const failure = new Error('cleanup');
    const onError = vi.fn();
    const { listener, url } = await listen({ onError, configure: () => ({ dispose: () => Promise.reject(failure) }) });

    await connectSocket(url);
    listener.dispose();
    await vi.waitFor(() => expect(onError).toHaveBeenCalledExactlyOnceWith(failure));
  });

  it('should_report_a_rejected_async_factory_once', async () => {
    const onError = vi.fn();
    const configure = () => Promise.reject(new Error('late'));
    const { url } = await listen({ configure: configure as unknown as WebSocketListenerOptions['configure'], onError });

    await once(new WebSocket(url), 'close');
    expect(onError).toHaveBeenCalledExactlyOnceWith(expect.any(TypeError));
  });

  it.each([false, true])('should_report_a_late_disposer_failure_once_with_async_rejection_%s', async (rejects) => {
    const failure = new Error('late cleanup');
    const callbackFailure = new Error('callback');
    const onError = vi.fn(() => {
      throw callbackFailure;
    });
    const configure = async () => ({
      dispose() {
        if (rejects) return Promise.reject(failure);
        throw failure;
      }
    });
    const { listener, url } = await listen({
      configure: configure as unknown as WebSocketListenerOptions['configure'],
      onError
    });
    const errors = captureErrors(listener);

    await once(new WebSocket(url), 'close');
    expect(onError.mock.calls).toEqual([[expect.any(TypeError)], [failure]]);
    expect(errors).toEqual([callbackFailure, callbackFailure]);
  });

  it('should_pass_errors_without_a_callback_to_the_error_handler_of_the_listener', async () => {
    const failure = new Error('registration failed');
    const { listener, url } = await listen({
      configure() {
        throw failure;
      }
    });
    const errors = captureErrors(listener);

    await once(new WebSocket(url), 'close');
    expect(errors).toEqual([failure]);
  });
});
