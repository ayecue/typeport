import { describe, expect, it, vi } from 'vitest';
import { Capabilities, ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { FailureCategory, Submission, Transport, WriteCompletion } from '@typeport/duplex-transport';
import { EndpointRegistration } from '@typeport/duplex-transport/endpoint';

import { WebSocketAttachment, WebSocketDriver } from '../src/index.js';
import { encode } from '@typeport/duplex-test-support/harness/transport-frames';
import { BrowserSocket, client, createReceiver, prepareDriver, provider, Socket } from './support/driver.js';

describe('WebSocketDriver', () => {
  it('should validate attachments before ownership and freeze the combination', () => {
    const socket = new Socket();

    expect(() => new WebSocketDriver(socket, [])).toThrow();
    expect(() => new WebSocketDriver(socket, [client, client])).toThrow();
    expect(() => new WebSocketDriver(socket, [Object.create(provider)])).toThrow();
    expect(() => new WebSocketDriver(socket, [{} as WebSocketAttachment])).toThrow();
    expect(() => new WebSocketDriver(socket, [client], { maxPayload: 2 ** 31 })).toThrow();
    expect(socket.pause).not.toHaveBeenCalled();

    const attachments = [client, provider];
    const driver = new WebSocketDriver(socket, attachments);

    attachments.pop();
    expect(Object.isFrozen(client)).toBe(true);
    expect(driver.capabilities).toBe(Capabilities.ALL);
    expect(Reflect.set(driver, 'capabilities', Capabilities.NONE)).toBe(false);
    expect(() => new WebSocketDriver(socket, [client])).toThrow();
    driver.dispose();
    driver.dispose();
    expect(socket.terminate).toHaveBeenCalledOnce();
  });

  it('should gate input and pause even with coalesced messages', () => {
    const { socket, driver, receiver } = prepareDriver();

    socket.deliver(new ArrayBuffer(4));
    expect(socket.pause).toHaveBeenCalledOnce();
    expect(driver.isWritable).toBe(false);

    const close = driver.open(receiver);

    expect(() => driver.open(receiver)).toThrow();
    expect(receiver.receive).not.toHaveBeenCalled();
    expect(socket.resume).toHaveBeenCalledOnce();
    receiver.receive.mockImplementationOnce(() => driver.pause()).mockImplementationOnce(() => driver.pause());
    socket.deliver('ignored');
    for (const byte of [1, 2, 3]) socket.deliver(Uint8Array.of(byte).buffer);
    expect(receiver.receive).toHaveBeenCalledExactlyOnceWith(Uint8Array.of(1));
    driver.resume();
    expect(receiver.receive).toHaveBeenLastCalledWith(Uint8Array.of(2));
    expect(socket.resume).toHaveBeenCalledOnce();
    driver.resume();
    expect(receiver.receive).toHaveBeenLastCalledWith(Uint8Array.of(3));
    expect(socket.resume).toHaveBeenCalledTimes(2);
    socket.close();
    socket.close();
    close();
    expect(receiver.handleEndOfStream).toHaveBeenCalledOnce();
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
  });

  it('should reject oversized input and limit the paused tail', () => {
    for (const paused of [false, true]) {
      const { socket, driver, receiver } = prepareDriver();

      driver.open(receiver);
      if (paused) {
        driver.pause();
        socket.deliver(new ArrayBuffer(16));
      }

      socket.deliver(new ArrayBuffer(paused ? 1 : 17));
      driver.resume();
      expect(receiver.receive).not.toHaveBeenCalled();
      expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Overload, undefined);
    }
  });

  it('should preserve paused input through clean EOF', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    driver.pause();
    socket.deliver(Uint8Array.of(42).buffer);
    socket.close();
    expect(receiver.handleEndOfStream).not.toHaveBeenCalled();
    driver.resume();
    expect(receiver.receive).toHaveBeenCalledExactlyOnceWith(Uint8Array.of(42));
    expect(receiver.handleEndOfStream).toHaveBeenCalledOnce();
    expect(receiver.receive).toHaveBeenCalledBefore(receiver.handleEndOfStream);
  });

  it('should use only the corresponding native callback for each receipt', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    expect(driver.writeCompletion).toBe(WriteCompletion.Tracked);
    expect(driver.submit(Uint8Array.of(1), 8)).toBe(Submission.PENDING);

    const finish = socket.send.mock.calls[0]![1]!;

    expect(receiver.completeWrite).not.toHaveBeenCalled();
    finish();
    expect(driver.submit(Uint8Array.of(2), 9)).toBe(Submission.PENDING);
    finish(new Error('duplicate'));
    expect(receiver.completeWrite).toHaveBeenCalledExactlyOnceWith(8);
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
    socket.send.mock.calls[1]![1]!(new Error('write failed'));
    expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss, FailureCategory.Write);
    expect(socket.terminate).toHaveBeenCalledOnce();
  });

  it('should ignore late receipts after shutdown', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    driver.submit(new Uint8Array(4), 1);
    driver.dispose();
    socket.send.mock.calls[0]![1]!();
    expect(receiver.completeWrite).not.toHaveBeenCalled();
  });

  it('should return inline completion and give a thrown failure precedence', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    socket.send.mockImplementationOnce((_, finish) => finish!());
    expect(driver.submit(Uint8Array.of(1), 1)).toBe(Submission.COMPLETE);
    socket.send.mockImplementationOnce((_, finish) => {
      finish!();
      throw new Error('write failed');
    });
    expect(driver.submit(Uint8Array.of(2), 2)).toEqual(
      Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write)
    );
    expect(receiver.completeWrite).not.toHaveBeenCalled();
    expect(socket.terminate).toHaveBeenCalledOnce();
  });

  it('should report exactly what the next submission accepts', () => {
    const { socket, driver, receiver } = prepareDriver();

    expect(driver.recordCapacity).toEqual({ available: 16, limit: 16 });
    driver.open(receiver);
    socket.bufferedAmount = 12;
    expect(driver.recordCapacity).toEqual({ available: 4, limit: 16 });
    expect(driver.submit(new Uint8Array(4), 1)).toBe(Submission.PENDING);
    socket.bufferedAmount = 20;
    expect(driver.recordCapacity).toEqual({ available: 0, limit: 16 });
    socket.bufferedAmount = 0;
    expect(driver.recordCapacity).toEqual({ available: 16, limit: 16 });
  });

  it('should refuse over capacity without retaining a batch', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    socket.bufferedAmount = 12;
    expect(driver.submit(new Uint8Array(5), 1)).toEqual(Submission.fail(ErrorCode.Overload));
    socket.bufferedAmount = 0;
    driver.resume();
    expect(socket.send).not.toHaveBeenCalled();
    expect(socket.terminate).toHaveBeenCalledOnce();
  });

  it('should preserve the native read order across repeated pauses and EOF', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    receiver.receive.mockImplementationOnce(() => driver.pause()).mockImplementationOnce(() => driver.pause());
    for (const byte of [1, 2, 3]) socket.deliver(Uint8Array.of(byte).buffer);
    expect(receiver.receive.mock.calls).toEqual([[Uint8Array.of(1)]]);
    socket.close();
    driver.resume();
    expect(receiver.receive.mock.calls).toEqual([[Uint8Array.of(1)], [Uint8Array.of(2)]]);
    expect(receiver.handleEndOfStream).not.toHaveBeenCalled();
    driver.resume();
    expect(receiver.receive).toHaveBeenLastCalledWith(Uint8Array.of(3));
    expect(receiver.handleEndOfStream).toHaveBeenCalledOnce();
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
  });

  it.each([
    ['bytes', 1, 16],
    ['messages', 1024, 0]
  ])('should limit the native read tail by %s', (_limit, count, size) => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    driver.pause();
    for (let index = 0; index < count; index++) socket.deliver(new ArrayBuffer(size));
    expect(receiver.handleDisconnect).not.toHaveBeenCalled();
    socket.deliver(new ArrayBuffer(1));
    expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Overload, undefined);
    driver.resume();
    expect(receiver.receive).not.toHaveBeenCalled();
    expect(socket.readyState).toBe(3);
  });

  it.each([2, 1025])('should route %i browser messages during read pressure', (count) => {
    const socket = new BrowserSocket();
    const batch = encode({ channel: 7, from: Role.Provider, connection: 1, frames: [{ kind: FrameKind.Ping }] });
    const maxPayload = count === 2 ? batch.byteLength : 16 * 1024 * 1024;
    const owner = Transport.prepare(new WebSocketDriver(socket, [client], { maxPayload }));
    const endpoint = new EndpointRegistration(owner.transport, { channel: 'probe', channelId: 7 }, Role.Client);
    const receive = vi.fn();

    endpoint.attach({ receive, close: endpoint.detach, handleDisconnect: endpoint.detach });
    try {
      owner.start();
      owner.transport.pause();
      for (let index = 0; index < count; index++) socket.deliver(batch.slice().buffer);
      expect(owner.transport.endReason).toBeUndefined();
      expect(receive).toHaveBeenCalledTimes(count);
      owner.transport.resume();
      expect(receive).toHaveBeenCalledTimes(count);
    } finally {
      owner.dispose();
    }
  });

  it('should apply the browser payload limit to each message during read pressure', () => {
    const { socket, driver, receiver } = prepareDriver(new BrowserSocket());

    driver.open(receiver);
    driver.pause();
    socket.deliver(new ArrayBuffer(16));
    socket.deliver(new ArrayBuffer(17));
    expect(receiver.receive).toHaveBeenCalledExactlyOnceWith(new Uint8Array(16));
    expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Overload, undefined);
  });

  it.each([
    ['browser', false, BrowserSocket],
    ['browser', true, BrowserSocket],
    ['native', false, Socket],
    ['native', true, Socket]
  ])('should apply read pressure before open on a %s socket with factory %s', (_kind, usesFactory, SocketType) => {
    const socket = new SocketType();
    const source = usesFactory ? { native: socket instanceof Socket, createSocket: () => socket } : socket;
    const receiver = createReceiver();

    socket.readyState = 0;

    const driver = new WebSocketDriver(source, [client]);

    driver.pause();
    driver.open(receiver);
    if (socket instanceof Socket) socket.pause.mockClear();
    socket.open();
    if (socket instanceof Socket) {
      expect(socket.pause).toHaveBeenCalledOnce();
      expect(socket.resume).not.toHaveBeenCalled();
    }

    socket.deliver(Uint8Array.of(1).buffer);
    expect(receiver.receive).toHaveBeenCalledTimes(socket instanceof Socket ? 0 : 1);
    driver.resume();
    expect(receiver.receive).toHaveBeenCalledExactlyOnceWith(Uint8Array.of(1));
    socket.deliver(Uint8Array.of(2).buffer);
    expect(receiver.receive).toHaveBeenLastCalledWith(Uint8Array.of(2));
  });

  it('should read after a resume before start', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.pause();
    driver.resume();
    driver.open(receiver);
    expect(socket.resume).toHaveBeenCalledOnce();
    socket.deliver(Uint8Array.of(1).buffer);
    expect(receiver.receive).toHaveBeenCalledOnce();
  });

  it('should defer EOF while paused without messages', () => {
    const { socket, driver, receiver } = prepareDriver();

    driver.open(receiver);
    driver.pause();
    socket.close();
    expect(receiver.handleEndOfStream).not.toHaveBeenCalled();
    driver.resume();
    expect(receiver.handleEndOfStream).toHaveBeenCalledOnce();
  });

  it('should deliver the remaining messages after a receiver error', () => {
    const { socket, driver, receiver } = prepareDriver();
    const failure = new Error('receive failed');

    driver.open(receiver);
    driver.pause();
    for (const byte of [1, 2]) socket.deliver(Uint8Array.of(byte).buffer);
    socket.close();
    receiver.receive.mockImplementationOnce(() => {
      socket.deliver(Uint8Array.of(3).buffer);
      throw failure;
    });
    receiver.handleEndOfStream.mockImplementationOnce(() => {
      throw new Error('end failed');
    });
    expect(() => driver.resume()).toThrow(failure);
    expect(receiver.receive.mock.calls).toEqual([[Uint8Array.of(1)], [Uint8Array.of(2)], [Uint8Array.of(3)]]);
    expect(receiver.handleEndOfStream).toHaveBeenCalledOnce();
  });
});
