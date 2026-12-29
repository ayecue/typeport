import { BATCH_RECEIVE_TAG, PORT_DISCONNECT_TAG } from '@typeport/duplex-local-messaging';
import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it, vi } from 'vitest';

import { createPortProbe } from './support/port.js';

describe('RelayPort', () => {
  it('should forward incoming byte views and buffers and ignore unknown records', async () => {
    const { remote, forward, close } = createPortProbe();
    const bytes = Uint8Array.of(1, 2, 3, 4);
    const view = bytes.subarray(1, 3);

    remote.postMessage(view);
    await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(1));
    expect(forward.mock.calls[0]![0]).toBeInstanceOf(Uint8Array);
    expect(Array.from(forward.mock.calls[0]![0]!)).toEqual([2, 3]);

    const buffer = Uint8Array.of(7, 8, 9).buffer;

    remote.postMessage(buffer);
    await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(2));
    expect(forward.mock.calls[1]![0]).toBeInstanceOf(Uint8Array);
    expect(Array.from(forward.mock.calls[1]![0]!)).toEqual([7, 8, 9]);

    remote.postMessage('other');
    remote.postMessage(42);
    remote.postMessage(null);
    remote.postMessage({ batch: [1, 2] });
    remote.postMessage([PORT_DISCONNECT_TAG.slice(0, 5), ErrorCode.Busy]);

    const sentinel = Uint8Array.of(11, 12, 13);

    remote.postMessage(sentinel);
    await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(3));

    expect(forward.mock.calls.map(([bytes]) => Array.from(bytes))).toEqual([
      [2, 3],
      [7, 8, 9],
      [11, 12, 13]
    ]);
    expect(forward.mock.calls.every(([bytes]) => bytes instanceof Uint8Array)).toBe(true);
    expect(close).not.toHaveBeenCalled();
  });

  it('should transfer sent buffers and complete each send receipt at most once', async () => {
    const { port, remote, forward, close, inbox } = createPortProbe();
    const ack = vi.fn();

    port.send(Uint8Array.of(5, 6), ack);
    expect(ack).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(inbox).toHaveLength(1));

    remote.postMessage(BATCH_RECEIVE_TAG);
    await vi.waitFor(() => expect(ack).toHaveBeenCalledTimes(1));

    remote.postMessage(BATCH_RECEIVE_TAG);
    remote.postMessage('unsolicited');

    const sentinel = Uint8Array.of(31, 32);

    remote.postMessage(sentinel);
    await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(1));

    expect(ack).toHaveBeenCalledTimes(1);
    expect(ack.mock.calls).toEqual([[]]);
    expect(forward.mock.calls.map(([bytes]) => Array.from(bytes))).toEqual([[31, 32]]);
    expect(close).not.toHaveBeenCalled();
  });

  it('should complete sequential sends in order as remote receipts arrive', async () => {
    const { port, remote, inbox } = createPortProbe();
    const firstAck = vi.fn();
    const secondAck = vi.fn();

    port.send(Uint8Array.of(9, 1), firstAck);
    await vi.waitFor(() => expect(inbox).toHaveLength(1));
    expect(inbox[0]).toBeInstanceOf(Uint8Array);
    expect(Array.from(inbox[0] as Uint8Array)).toEqual([9, 1]);
    expect(firstAck).not.toHaveBeenCalled();

    remote.postMessage(BATCH_RECEIVE_TAG);
    await vi.waitFor(() => expect(firstAck).toHaveBeenCalledTimes(1));
    expect(secondAck).not.toHaveBeenCalled();

    port.send(Uint8Array.of(2, 3), secondAck);
    await vi.waitFor(() => expect(inbox).toHaveLength(2));
    expect(secondAck).not.toHaveBeenCalled();

    remote.postMessage(BATCH_RECEIVE_TAG);
    await vi.waitFor(() => expect(secondAck).toHaveBeenCalledTimes(1));
    expect(firstAck).toHaveBeenCalledTimes(1);
  });

  it('should post batch received to remote when acknowledging', async () => {
    const { port, inbox } = createPortProbe();

    expect(inbox).toEqual([]);
    port.acknowledge();

    await vi.waitFor(() => expect(inbox).toEqual([BATCH_RECEIVE_TAG]));
  });

  it('should report a close failure when sending a detached buffer and still send later batches', async () => {
    const { port, close, inbox } = createPortProbe();
    const ack1 = vi.fn();
    const ack2 = vi.fn();
    const buffer = Uint8Array.of(1, 2);

    port.send(buffer, ack1);
    expect(buffer.byteLength).toBe(0);

    expect(() => port.send(buffer, ack2)).not.toThrow();
    expect(close).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss);
    expect(ack2).not.toHaveBeenCalled();
    expect(ack1).not.toHaveBeenCalled();

    const fresh = Uint8Array.of(3, 4);

    port.send(fresh, ack2);
    await vi.waitFor(() => expect(inbox).toHaveLength(2));
    expect(Array.from(inbox[1] as Uint8Array)).toEqual([3, 4]);
  });

  it('should report decoded and fallback disconnect reasons from remote', async () => {
    const first = createPortProbe();

    first.remote.postMessage([PORT_DISCONNECT_TAG, ErrorCode.Denial]);
    await vi.waitFor(() => expect(first.close).toHaveBeenCalledWith(ErrorCode.Denial));
    expect(first.forward).not.toHaveBeenCalled();

    const second = createPortProbe();

    second.remote.postMessage([PORT_DISCONNECT_TAG, 0xffff]);
    await vi.waitFor(() => expect(second.close).toHaveBeenCalledWith(ErrorCode.ConnectionLoss));
  });

  it('should emit the disconnect frame and close idempotently on disconnect', async () => {
    const { port, remote, inbox, forward, close } = createPortProbe();
    const ack = vi.fn();
    const remoteClose = new Promise<void>((resolve) => {
      remote.addEventListener('close', () => resolve(), { once: true });
    });

    remote.postMessage(Uint8Array.of(4, 2));
    await vi.waitFor(() => expect(forward).toHaveBeenCalledTimes(1));

    port.send(Uint8Array.of(9, 1), ack);
    await vi.waitFor(() => expect(inbox).toHaveLength(1));
    expect(Array.from(inbox[0] as Uint8Array)).toEqual([9, 1]);
    expect(ack).not.toHaveBeenCalled();

    port.disconnect(ErrorCode.Timeout);

    expect(ack).toHaveBeenCalledTimes(1);
    expect(ack.mock.calls).toEqual([[]]);

    port.disconnect(ErrorCode.Panic);
    port.disconnect(ErrorCode.ConnectionLoss);

    await remoteClose;

    port.disconnect(ErrorCode.Busy);

    expect(ack).toHaveBeenCalledTimes(1);
    expect(ack.mock.calls).toEqual([[]]);
    expect(inbox).toHaveLength(2);
    expect(inbox[1]).toEqual([PORT_DISCONNECT_TAG, ErrorCode.Timeout]);
    expect(close).not.toHaveBeenCalled();

    remote.postMessage(Uint8Array.of(1, 2));
    remote.postMessage(BATCH_RECEIVE_TAG);
    expect(forward).toHaveBeenCalledTimes(1);
    expect(Array.from(forward.mock.calls[0]![0]!)).toEqual([4, 2]);
    expect(ack).toHaveBeenCalledTimes(1);
    expect(inbox).toHaveLength(2);
  });
});
