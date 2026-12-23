import { describe, expect, it, vi } from 'vitest';

import { WebSocketDriver } from '../src/index.js';

function setup() {
  const socket = {
    CONNECTING: 0,
    OPEN: 1,
    readyState: 0,
    bufferedAmount: 0,
    onopen: () => {},
    close: vi.fn(),
    send(batch: Uint8Array) {
      this.bufferedAmount += batch.byteLength;
    }
  };
  const driver = new WebSocketDriver({
    url: 'ws://example.test',
    maxPendingBytes: 10,
    WebSocket: class {
      constructor() {
        return socket;
      }
    } as unknown as typeof WebSocket
  });
  const receiver = { receive: vi.fn(), handleDisconnect: vi.fn() };
  const close = driver.open(receiver);

  return { driver, socket, receiver, close };
}

describe('WebSocketDriver', () => {
  it('counts connecting and buffered bytes once, until drain or teardown', () => {
    const { driver, socket, close } = setup();

    driver.send(new Uint8Array(10));
    expect(driver.getQueuedBytes()).toBe(10);
    socket.readyState = socket.OPEN;
    socket.onopen();
    expect(driver.getQueuedBytes()).toBe(10);
    socket.bufferedAmount = 3;
    expect(driver.getQueuedBytes()).toBe(3);
    close();
    expect(driver.getQueuedBytes()).toBe(0);
  });

  it('enforces the driver cap while connecting', () => {
    const { driver, receiver } = setup();

    driver.send(new Uint8Array(8));
    driver.send(new Uint8Array(8));
    expect(receiver.handleDisconnect).toHaveBeenCalledOnce();
    expect(driver.getQueuedBytes()).toBe(0);
  });
});
