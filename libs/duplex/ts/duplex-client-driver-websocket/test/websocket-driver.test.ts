import { Security, SecurityRole } from '@typeport/duplex-security';
import { collectTransportMetrics, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { createEventLog, takeLogReader } from '@typeport/duplex-event-log';
import { describe, expect, it, vi } from 'vitest';
import { Submission, Transport, WriteCompletion } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';

import { WebSocketConnector } from '../src/index.js';
import { Log, UserChannel } from './calculator.client.generated.js';
import { createDriver, FakeSocket, ResponderDriver, setUp } from './support/driver.js';

describe('WebSocketDriver', () => {
  it('should_validate_options_before_dial_and_cancel_unstarted_connections', () => {
    const dial = vi.fn();

    class ClientSocket extends FakeSocket {
      constructor(url: string) {
        super();
        dial(url);
      }
    }

    for (const url of ['http://example.test', 'ws://example.test/#part', 'ws://user@example.test'])
      expect(() => WebSocketConnector.connect({ url, WebSocket: ClientSocket })).toThrow();

    const options = { url: 'wss://example.test/duplex', WebSocket: ClientSocket };

    expect(() => WebSocketConnector.connect({ ...options, maxPayload: 0 })).toThrow();

    const cancelled = WebSocketConnector.connect(options);

    cancelled.dispose();

    const owner = WebSocketConnector.connect(options);

    expect(dial).not.toHaveBeenCalled();
    owner.start();
    expect(dial).toHaveBeenCalledExactlyOnceWith(options.url);
    owner.dispose();
  });

  it('should_stop_an_adopted_socket_before_start_without_delivering_input', () => {
    const socket = new FakeSocket();
    const observe = vi.spyOn(socket, 'addEventListener');
    const owner = WebSocketConnector.adopt(socket);

    expect(observe.mock.calls.map(([type]) => type)).not.toContain('message');
    owner.dispose();
    owner.dispose();
    expect(socket.close).toHaveBeenCalledOnce();
  });

  it('should_report_a_single_disconnect_after_error_and_close', () => {
    const { socket, receiver, close } = setUp();

    socket.dispatchEvent(new Event('error'));
    socket.dispatchEvent(new CloseEvent('close'));
    socket.open();
    close();
    expect(receiver.handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss, undefined);
    expect(receiver.resumeWrites).not.toHaveBeenCalled();
    expect(socket.close).toHaveBeenCalledOnce();
  });

  it('should_report_unwritable_while_connecting_and_wake_writer_on_open', () => {
    const { driver, socket, receiver, close } = setUp();

    expect(driver.writeCompletion).toBe(WriteCompletion.Untracked);
    expect(driver.isWritable).toBe(false);
    expect(driver.notifiesCapacity).toBe(true);
    expect(driver.getQueuedBytes()).toBe(0);

    socket.open();
    expect(driver.isWritable).toBe(true);
    expect(driver.notifiesCapacity).toBe(false);
    expect(receiver.resumeWrites).toHaveBeenCalledOnce();

    expect(driver.submit(new Uint8Array(10), 0)).toBe(Submission.UNTRACKED);
    expect(driver.getQueuedBytes()).toBe(10);
    socket.bufferedAmount = 3;
    expect(driver.getQueuedBytes()).toBe(3);
    close();
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.isWritable).toBe(false);
  });

  it('should_distinguish_hard_driver_limit_overload_from_socket_close', async () => {
    const { driver: cappedDriver, socket: cappedSocket } = createDriver(10);
    const capped = Transport.prepare(cappedDriver);
    const cappedTransport = capped.transport;
    const cappedUser = new UserChannel(cappedTransport, { healthCheck: false });

    capped.start();
    cappedSocket.open();
    await vi.waitFor(() => expect(cappedTransport.endReason).toBe(ErrorCode.Overload));
    expect(cappedUser.closeReason).toBe(ErrorCode.Overload);
    expect(cappedDriver.getQueuedBytes()).toBe(0);

    const { driver: closingDriver, socket: closingSocket } = createDriver(1024);
    const closing = Transport.prepare(closingDriver);
    const closingTransport = closing.transport;
    const closingUser = new UserChannel(closingTransport, { healthCheck: false });

    closing.start();
    closingSocket.readyState = 3;
    closingSocket.dispatchEvent(new CloseEvent('close'));
    await vi.waitFor(() => expect(closingTransport.endReason).toBe(ErrorCode.ConnectionLoss));
    expect(closingUser.closeReason).toBe(ErrorCode.ConnectionLoss);
  });

  it('should_resume_open_after_socket_opens_with_health_checks_disabled', async () => {
    const socket = new FakeSocket();
    const owner = WebSocketConnector.adopt(socket, { maxPendingBytes: 1024 });
    const { transport } = owner;
    const user = new UserChannel(transport, { healthCheck: false });

    owner.start();
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(socket.sent).toHaveLength(0);

    socket.open();
    await vi.waitFor(() => expect(socket.sent).toHaveLength(1));
    expect(transport.endReason).toBeUndefined();
    user.close();
    owner.dispose();
  });

  it('should_resume_first_secure_handshake_and_open_when_socket_opens_with_health_checks_disabled', async () => {
    const { driver, socket } = createDriver(65_536);
    const responderDriver = new ResponderDriver();
    const responder = Transport.prepare(responderDriver, {
      security: new Security({ role: SecurityRole.Responder })
    });
    const initiator = Transport.prepare(driver, {
      security: new Security({ role: SecurityRole.Initiator })
    });
    const user = new UserChannel(initiator.transport, { healthCheck: false });

    responder.start();
    initiator.start();
    user.send(new Log({ text: 'after-open' }));
    await new Promise((resolve) => setTimeout(resolve, 10));
    expect(socket.sent).toHaveLength(0);

    socket.open();
    await vi.waitFor(() => expect(socket.sent).toHaveLength(1));

    responderDriver.deliver(socket.sent[0]!);
    expect(responderDriver.sent).toHaveLength(1);

    const reply = responderDriver.sent[0]!;

    socket.dispatchEvent(
      new MessageEvent('message', {
        data: reply.buffer.slice(reply.byteOffset, reply.byteOffset + reply.byteLength)
      })
    );
    // Final handshake record plus sealed Open batch are both sent once socket is open.
    await vi.waitFor(() => expect(socket.sent.length).toBeGreaterThanOrEqual(3));
    expect(initiator.transport.endReason).toBeUndefined();
    expect(responder.transport.endReason).toBeUndefined();
    user.close();
    initiator.dispose();
    responder.dispose();
  });

  it('should_omit_tracked_completion_and_submission_failure_metrics_on_websocket_transport', async () => {
    const { driver, socket } = createDriver(10);
    const owner = Transport.prepare(driver, {
      metrics: collectTransportMetrics,
      logging: createEventLog({ level: 'warning', capacity: 8 })
    });
    const { transport } = owner;
    const metrics = getTransportMetrics(transport)!;
    const log = takeLogReader(transport)!;

    new UserChannel(transport, { healthCheck: false });
    owner.start();
    socket.open();
    await vi.waitFor(() => expect(transport.endReason).toBe(ErrorCode.Overload));

    const final = metrics.read();

    expect(final.state).toBe('ended');
    expect(final.endReason).toBe(ErrorCode.Overload);
    expect(final.recordsSubmitted).toBe(1);
    expect(final.recordsCompleted).toBeUndefined();
    expect(final.submissionFailures).toBeUndefined();
    expect(final.failureCategory).toBeUndefined();
    expect(log.endDetails).toEqual({ reason: ErrorCode.Overload, failureCategory: undefined });
  });

  it.each(['connect', 'adopt'])('should_install_the_transport_options_of_%s', async (method) => {
    const socket = new FakeSocket();

    class ClientSocket {
      constructor() {
        return socket;
      }
    }

    const transport = {
      security: new Security({ role: SecurityRole.Initiator }),
      metrics: collectTransportMetrics,
      logging: createEventLog({ level: 'warning', capacity: 8 })
    };
    const owner =
      method === 'connect'
        ? WebSocketConnector.connect({
            url: 'ws://example.test',
            WebSocket: ClientSocket as unknown as new (url: string) => FakeSocket,
            transport
          })
        : WebSocketConnector.adopt(socket, { transport });
    const user = new UserChannel(owner.transport, { healthCheck: false });

    expect(getTransportMetrics(owner.transport)).toBeDefined();
    expect(takeLogReader(owner.transport)).toBeDefined();
    owner.start();
    socket.open();
    await vi.waitFor(() => expect(socket.sent).toHaveLength(1));
    socket.dispatchEvent(new MessageEvent('message', { data: new ArrayBuffer(8) }));
    expect(owner.transport.endReason).toBe(ErrorCode.Insecure);
    expect(user.closeReason).toBe(ErrorCode.Insecure);
  });

  it('should_reject_misplaced_options_before_taking_the_socket', () => {
    const socket = new FakeSocket();
    const createSecurity = new Security({ role: SecurityRole.Initiator });
    const adopt = WebSocketConnector.adopt as (...values: unknown[]) => { dispose(): void };
    const connect = WebSocketConnector.connect as (...values: unknown[]) => { dispose(): void };
    const url = 'ws://example.test';

    for (const options of [
      { security: createSecurity },
      { metrics: collectTransportMetrics },
      { logging: createEventLog({ level: 'warning', capacity: 8 }) },
      { scheduler: {} },
      Object.create({ security: createSecurity }) as object,
      { transport: { maxPayload: 1 } },
      { transport: { maxPendingBytes: 1 } },
      { transport: { transport: {} } },
      { transport: null }
    ]) {
      expect(() => adopt(socket, options)).toThrow(TypeError);
      expect(() => connect(Object.assign(Object.create(options) as object, { url }))).toThrow(TypeError);
    }

    // @ts-expect-error Transport options belong in options.transport.
    expect(() => WebSocketConnector.adopt(socket, { security: createSecurity })).toThrow(TypeError);
    expect(() => adopt(socket, 1)).toThrow(TypeError);
    expect(() => adopt(socket, {}, { security: createSecurity })).toThrow(TypeError);
    expect(() => connect({ url }, { security: createSecurity })).toThrow(TypeError);
    expect(socket.close).not.toHaveBeenCalled();
    adopt(socket, { security: undefined }).dispose();
    expect(socket.close).toHaveBeenCalledOnce();
  });
});
