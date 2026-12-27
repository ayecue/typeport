import { ErrorCode } from '@typeport/duplex-core';
import { Submission } from '@typeport/duplex-transport';
import { BATCH_RECEIVE_TAG, PORT_DISCONNECT_TAG } from '@typeport/duplex-local-messaging';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { createDriver, startTransport } from './support/attach.js';
import { PageChannel } from '@typeport/duplex-test-support/fixtures/echo.client';
import { NO_CHECKS } from './support/echo.js';
import { createPorts } from '@typeport/duplex-test-support/harness/ports';

describe('PortDriver', () => {
  it('should transfer only the submitted range and detach exact buffers', async () => {
    const { port1, port2 } = createPorts();
    const driver = createDriver(port1);
    const completeWrite = vi.fn();
    const close = driver.open({ receive() {}, handleDisconnect() {}, completeWrite });
    const received: Uint8Array[] = [];

    onTestFinished(close);
    port2.onmessage = ({ data }: MessageEvent<Uint8Array>) => {
      received.push(data);
      port2.postMessage(BATCH_RECEIVE_TAG);
    };

    const storage = Uint8Array.of(9, 1, 2, 9);

    expect(driver.submit(storage.subarray(1, 3), 1)).toBe(Submission.PENDING);
    expect(driver.getQueuedBytes()).toBe(2);
    await vi.waitFor(() => expect(completeWrite).toHaveBeenCalledWith(1));
    expect(storage.byteLength).toBe(4);
    expect(received[0]!.buffer.byteLength).toBe(2);
    expect(received[0]).toEqual(Uint8Array.of(1, 2));

    const exact = Uint8Array.of(3, 4);

    expect(driver.submit(exact, 2)).toBe(Submission.PENDING);
    expect(exact.buffer.byteLength).toBe(0);
    await vi.waitFor(() => expect(completeWrite).toHaveBeenCalledWith(2));
    expect(received[1]).toEqual(Uint8Array.of(3, 4));
  });

  it('should keep a closed channel exclusive until drained and resumed', async () => {
    const { port1, port2 } = createPorts();
    const driver = createDriver(port1);
    const transport = startTransport(driver);
    const page = new PageChannel(transport, NO_CHECKS);
    const replace = () => startTransport(createDriver(port1));

    await vi.waitFor(() => expect(driver.isWritable).toBe(false));
    page.close();
    expect(replace).toThrow('active transport');
    transport.pause();
    port2.onmessage = () => port2.postMessage(BATCH_RECEIVE_TAG);
    await transport.drain();
    expect(replace).toThrow('active transport');
    transport.resume();
    expect(replace().endReason).toBeUndefined();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should reserve ownership before start and release it on failure', () => {
    const { port1 } = createPorts();
    const open = () => startTransport(createDriver(port1));
    const remove = vi.spyOn(port1, 'removeEventListener');
    const post = vi.spyOn(port1, 'postMessage').mockImplementationOnce(() => {
      throw new Error('disconnect failed');
    });

    vi.spyOn(port1, 'start').mockImplementationOnce(() => {
      expect(open).toThrow('active transport');
      expect(post).not.toHaveBeenCalled();
      throw new Error('start failed');
    });
    expect(open).toThrow('start failed');
    expect(post).toHaveBeenCalledExactlyOnceWith([PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss]);
    expect(remove).toHaveBeenCalledWith('message', expect.any(Function));
    expect(remove).toHaveBeenCalledWith('close', expect.any(Function));
    expect(open().endReason).toBeUndefined();
  });
});
