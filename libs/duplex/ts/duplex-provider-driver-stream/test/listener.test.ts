import { once } from 'node:events';
import { createConnection } from 'node:net';

import { describe, expect, it, vi } from 'vitest';
import { Capabilities, ErrorCode } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { ClientStreamDriver, clientStreamAttachment } from '@typeport/duplex-client-driver-stream';
import { StreamDriver } from '@typeport/duplex-transport-stream';

import { ProviderStreamDriver, type ListenOptions } from '../src/index.js';
import { getAddress, limits } from './support/listener.js';

describe('TCP listener', () => {
  it('should_cancel_before_bind_and_release_a_partial_listener', async () => {
    const controller = new AbortController();
    const options = { ...limits, configure: vi.fn(), onError: vi.fn(), signal: controller.signal };
    const listening = ProviderStreamDriver.listen(options);

    controller.abort();
    await expect(listening).rejects.toMatchObject({ name: 'AbortError' });
    await expect(ProviderStreamDriver.listen(options)).rejects.toMatchObject({ name: 'AbortError' });
    expect(options.configure).not.toHaveBeenCalled();
    expect(options.onError).not.toHaveBeenCalled();
  });

  it('should_dial_only_on_start_and_release_connections_on_listener_disposal', async () => {
    const dispose = vi.fn();
    const configure = vi.fn((_transport: Transport) => ({ dispose }));
    const onError = vi.fn();
    const listener = await ProviderStreamDriver.listen({ ...limits, configure, onError });
    const client = ClientStreamDriver.dial(getAddress(listener));

    try {
      await new Promise<void>((resolve) => setImmediate(resolve));
      expect(configure).not.toHaveBeenCalled();
      client.start();
      await vi.waitFor(() => expect(configure).toHaveBeenCalledOnce());

      const [transport] = configure.mock.calls[0];

      expect(transport.driver.capabilities).toBe(Capabilities.PROVIDER | Capabilities.PERSISTENT);
      expect(transport.driver.transport).toBe('tcp');
      expect(client.transport.driver.capabilities).toBe(Capabilities.CLIENT | Capabilities.PERSISTENT);

      const refused = createConnection(getAddress(listener));

      await once(refused, 'close');
      expect(configure).toHaveBeenCalledOnce();
      expect(dispose).not.toHaveBeenCalled();
      listener.dispose();
      listener.dispose();
      expect(dispose).toHaveBeenCalledOnce();
      expect(transport.endReason).toBeDefined();
      await vi.waitFor(() => expect(client.transport.endReason).toBe(ErrorCode.ConnectionLoss));
      expect(listener.address).toBeNull();
      expect(onError).not.toHaveBeenCalled();
    } finally {
      client.dispose();
      listener.dispose();
    }
  });

  it('should_release_a_failed_configuration_and_accept_the_next_connection', async () => {
    const failure = new Error('registration failed');
    const dispose = vi.fn();
    const configure = vi
      .fn((_transport: Transport) => ({ dispose }))
      .mockImplementationOnce(() => {
        throw failure;
      });
    const onError = vi.fn();
    const additionalAttachments = [clientStreamAttachment];
    const listener = await ProviderStreamDriver.listen({ ...limits, additionalAttachments, configure, onError });

    try {
      additionalAttachments.length = 0;

      const first = createConnection(getAddress(listener));

      await once(first, 'close');
      expect(onError).toHaveBeenCalledExactlyOnceWith(failure);
      expect(configure.mock.calls[0][0].endReason).toBeDefined();

      const second = createConnection(getAddress(listener));

      await vi.waitFor(() => expect(configure).toHaveBeenCalledTimes(2));
      expect(configure.mock.calls[1][0].driver.capabilities).toBe(Capabilities.ALL);
      second.end();
      await vi.waitFor(() => expect(dispose).toHaveBeenCalledOnce());
    } finally {
      listener.dispose();
    }
  });

  it('should_dispose_handles_returned_after_reentrant_shutdown', async () => {
    const dispose = vi.fn();
    const onError = vi.fn();
    const listener = await ProviderStreamDriver.listen({
      ...limits,
      configure() {
        listener.dispose();

        return { dispose };
      },
      onError
    });
    const client = createConnection(getAddress(listener));

    await once(client, 'close');
    expect(dispose).toHaveBeenCalledOnce();
    expect(onError).not.toHaveBeenCalled();
  });

  it.each(['timeout', 'fin', 'reset'])('should_report_connection_loss_before_scope_disposal_on_%s', async (end) => {
    const dispose = vi.fn();
    const configure = vi.fn((transport: Transport) => ({ dispose: () => dispose(transport.endReason) }));
    const listener = await ProviderStreamDriver.listen({
      ...limits,
      idleTimeoutMs: end === 'timeout' ? 100 : 0,
      configure,
      onError: vi.fn()
    });
    const client = createConnection(getAddress(listener));

    try {
      const closed = once(client, 'close');

      await once(client, 'connect');
      if (end === 'fin') client.end();
      if (end === 'reset') client.resetAndDestroy();
      await closed;
      await vi.waitFor(() => expect(dispose).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss));
    } finally {
      client.destroy();
      listener.dispose();
    }
  });

  it('should_isolate_invalid_framing_and_keep_a_sibling_connection_open', async () => {
    const dispose = vi.fn();
    const configure = vi.fn((_transport: Transport) => ({ dispose }));
    const listener = await ProviderStreamDriver.listen({ ...limits, maxConnections: 2, configure, onError: vi.fn() });
    const first = createConnection(getAddress(listener));
    const second = createConnection(getAddress(listener));

    try {
      await vi.waitFor(() => expect(configure).toHaveBeenCalledTimes(2));

      const closed = once(first, 'close');

      first.write(Buffer.alloc(10, 0x80));
      await closed;
      await vi.waitFor(() => expect(dispose).toHaveBeenCalledOnce());
      expect(configure.mock.calls[0][0].endReason).toBe(ErrorCode.ConnectionLoss);
      expect(configure.mock.calls[1][0].endReason).toBeUndefined();
      expect(second.destroyed).toBe(false);
    } finally {
      first.destroy();
      second.destroy();
      listener.dispose();
    }
  });

  it('should_finish_every_connection_when_scope_and_error_callbacks_throw', async () => {
    const failure = new Error('dispose failed');
    const dispose = vi.fn(() => {
      throw failure;
    });
    const configure = vi.fn((_transport: Transport) => ({ dispose }));
    const onError = vi.fn((_error: unknown) => {
      throw new Error('observer failed');
    });
    const listener = await ProviderStreamDriver.listen({ ...limits, maxConnections: 2, configure, onError });
    const clients = [createConnection(getAddress(listener)), createConnection(getAddress(listener))];

    try {
      const closed = Promise.all(clients.map((client) => once(client, 'close')));

      await vi.waitFor(() => expect(configure).toHaveBeenCalledTimes(2));
      expect(() => listener.dispose()).not.toThrow();
      await closed;
      expect(dispose).toHaveBeenCalledTimes(2);
      expect(onError.mock.calls).toEqual([[failure], [failure]]);
      for (const [transport] of configure.mock.calls) expect(transport.endReason).toBe(ErrorCode.ClosedChannel);
    } finally {
      for (const client of clients) client.destroy();
      listener.dispose();
    }
  });

  it('should_report_start_failure_before_cleanup_failure', async () => {
    const failure = new Error('start failed');
    const cleanup = new Error('scope failed');
    const open = vi.spyOn(StreamDriver.prototype, 'open').mockImplementationOnce(() => {
      throw failure;
    });
    const onError = vi.fn();
    const listener = await ProviderStreamDriver.listen({
      ...limits,
      configure: () => ({
        dispose() {
          throw cleanup;
        }
      }),
      onError
    });

    try {
      await once(createConnection(getAddress(listener)), 'close');
      expect(onError.mock.calls).toEqual([[failure], [cleanup]]);
    } finally {
      open.mockRestore();
      listener.dispose();
    }
  });

  it('should_observe_late_configuration_rejection_even_if_on_error_rejects', async () => {
    const failure = new Error('late rejection');
    let reject!: (error: unknown) => void;
    const pending = new Promise<never>((_resolve, fail) => {
      reject = fail;
    });
    const onError = vi.fn((_error: unknown) => Promise.reject(new Error('observer rejected')));
    const listener = await ProviderStreamDriver.listen({
      ...limits,
      // @ts-expect-error Plain JS callers can supply asynchronous configuration.
      configure: () => pending,
      onError
    });

    try {
      await once(createConnection(getAddress(listener)), 'close');
      expect(onError).toHaveBeenCalledExactlyOnceWith(expect.any(TypeError));
      listener.dispose();
      reject(failure);
      await new Promise((resolve) => setImmediate(resolve));
      expect(onError).toHaveBeenCalledExactlyOnceWith(expect.any(TypeError));
    } finally {
      listener.dispose();
    }
  });

  it.each([undefined, {}])('should_report_only_the_type_error_for_a_late_value_without_a_disposer_%j', async (late) => {
    const onError = vi.fn();
    const configure = async () => late;
    const listener = await ProviderStreamDriver.listen({
      ...limits,
      configure: configure as unknown as ListenOptions['configure'],
      onError
    });

    try {
      await once(createConnection(getAddress(listener)), 'close');
      expect(onError).toHaveBeenCalledExactlyOnceWith(expect.any(TypeError));
    } finally {
      listener.dispose();
    }
  });

  it.each([false, true])('should_report_a_late_disposer_failure_once_with_async_rejection_%s', async (rejects) => {
    const failure = new Error('late cleanup');
    const onError = vi.fn((_error: unknown) => Promise.reject(new Error('observer rejected')));
    const configure = async () => ({
      dispose() {
        if (rejects) return Promise.reject(failure);
        throw failure;
      }
    });
    const listener = await ProviderStreamDriver.listen({
      ...limits,
      configure: configure as unknown as ListenOptions['configure'],
      onError
    });

    try {
      await once(createConnection(getAddress(listener)), 'close');
      expect(onError.mock.calls).toEqual([[expect.any(TypeError)], [failure]]);
    } finally {
      listener.dispose();
    }
  });

  it('should_report_an_asynchronous_cleanup_rejection_once', async () => {
    const failure = new Error('cleanup');
    const configure = vi.fn(() => ({ dispose: () => Promise.reject(failure) }));
    const onError = vi.fn();
    const listener = await ProviderStreamDriver.listen({ ...limits, configure, onError });
    const client = createConnection(getAddress(listener));

    try {
      await vi.waitFor(() => expect(configure).toHaveBeenCalledOnce());

      const closed = once(client, 'close');

      listener.dispose();
      await closed;
      expect(onError).toHaveBeenCalledExactlyOnceWith(failure);
    } finally {
      client.destroy();
      listener.dispose();
    }
  });

  it.each([
    { host: '' },
    { port: -1 },
    { backlog: 0 },
    { maxConnections: 1.5 },
    { idleTimeoutMs: -1 },
    { maxConnections: undefined }
  ])('should_reject_invalid_listener_limits_%j', async (overrides) => {
    const options = { ...limits, configure: () => ({ dispose() {} }), onError: vi.fn(), ...overrides };

    await expect(ProviderStreamDriver.listen(options as ListenOptions)).rejects.toThrow();
  });
});
