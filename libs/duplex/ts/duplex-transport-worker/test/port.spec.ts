import { ErrorCode } from '@typeport/duplex-core';
import { Submission } from '@typeport/duplex-transport';
import { BATCH_RECEIVED, PORT_DISCONNECTED } from '@typeport/duplex-local-messaging';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { createDriver, startTransport } from './support/attach.js';
import { PageChannel } from './support/echo.client.generated.js';
import { NO_CHECKS } from './support/echo.js';
import { createPorts } from './support/ports.js';

describe('PortDriver', () => {
  it('should_transfer_only_the_submitted_range_and_detach_exact_buffers', async () => {
    const { port1, port2 } = createPorts();
    const driver = createDriver(port1);
    const completeWrite = vi.fn();
    const close = driver.open({ receive() {}, handleDisconnect() {}, completeWrite });
    const received: Uint8Array[] = [];

    onTestFinished(close);
    port2.onmessage = ({ data }: MessageEvent<Uint8Array>) => {
      received.push(data);
      port2.postMessage(BATCH_RECEIVED);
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

  it('should_keep_a_closed_channel_exclusive_until_drained_and_resumed', async () => {
    const { port1, port2 } = createPorts();
    const driver = createDriver(port1);
    const transport = startTransport(driver);
    const page = new PageChannel(transport, NO_CHECKS);
    const replace = () => startTransport(createDriver(port1));

    await vi.waitFor(() => expect(driver.isWritable).toBe(false));
    page.close();
    expect(replace).toThrow('active transport');
    transport.pauseReading();
    port2.onmessage = () => port2.postMessage(BATCH_RECEIVED);
    await transport.drain();
    expect(replace).toThrow('active transport');
    transport.resumeReading();
    expect(replace().endReason).toBeUndefined();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should_reserve_ownership_before_start_and_release_it_on_failure', () => {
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
    expect(post).toHaveBeenCalledExactlyOnceWith([PORT_DISCONNECTED, ErrorCode.ConnectionLoss]);
    expect(remove).toHaveBeenCalledWith('message', expect.any(Function));
    expect(remove).toHaveBeenCalledWith('close', expect.any(Function));
    expect(open().endReason).toBeUndefined();
  });
});
