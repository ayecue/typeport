import { once } from 'node:events';
import { createServer, type AddressInfo, type Socket } from 'node:net';

import { describe, expect, it, vi } from 'vitest';
import { ErrorCode } from '@typeport/duplex-core';

import { ClientStreamDriver } from '../src/index.js';

describe('Client dialing', () => {
  it('should_validate_the_destination_and_abort_before_start', () => {
    const controller = new AbortController();
    const destination = { host: '127.0.0.1', port: 12345, signal: controller.signal };

    expect(() => ClientStreamDriver.dial({ ...destination, host: '' })).toThrow();
    expect(() => ClientStreamDriver.dial({ ...destination, port: 0 })).toThrow();

    const owner = ClientStreamDriver.dial(destination);

    controller.abort();
    expect(() => owner.start()).toThrow();
    expect(() => ClientStreamDriver.dial(destination)).toThrow();
    owner.dispose();
  });

  it('should_cancel_an_incomplete_tls_connection', async () => {
    const host = '127.0.0.1';
    const controller = new AbortController();
    const server = createServer();

    server.listen(0, host);
    await once(server, 'listening');

    const port = (server.address() as AddressInfo).port;
    const owner = ClientStreamDriver.dial({ host, port, tls: {}, signal: controller.signal });
    const accepted = once(server, 'connection');

    try {
      owner.start();

      const [socket] = (await accepted) as [Socket];
      const closed = once(socket, 'close');

      socket.resume();
      controller.abort();
      await closed;
      await vi.waitFor(() => expect(owner.transport.endReason).toBe(ErrorCode.ConnectionLoss));
    } finally {
      owner.dispose();
      server.close();
    }
  });
});
