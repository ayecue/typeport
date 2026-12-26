import { ChannelError, Submission } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import { BATCH_RECEIVED, PORT_DISCONNECTED } from '@typeport/duplex-local-messaging';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { createDriver, startTransport } from './support/attach.js';
import { PageChannel, Shout } from './support/echo.client.generated.js';
import { Echoer, NO_CHECKS } from './support/echo.js';
import { WorkerChannel } from './support/echo.provider.generated.js';
import { collectTransportMetrics, getTransportMetrics } from './support/monitoring.js';
import { createSecurity } from './support/security.js';
import { TestTarget } from './support/target.js';

describe('port lifecycle', () => {
  it('should_complete_synchronous_receipts_without_a_callback', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const completeWrite = vi.fn();
    const close = driver.open({ receive() {}, handleDisconnect() {}, completeWrite });

    onTestFinished(close);
    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(BATCH_RECEIVED);
      target.dispatch(BATCH_RECEIVED);
    });
    expect(driver.submit(batch, 1)).toBe(Submission.COMPLETE);
    expect(completeWrite).not.toHaveBeenCalled();
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.submit(batch, 2)).toBe(Submission.PENDING);
    target.dispatch(BATCH_RECEIVED);
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(2);
  });

  it('should_exchange_requests_over_two_synchronous_ports', async () => {
    const page = new TestTarget();
    const worker = new TestTarget();

    page.postMessage.mockImplementation((message) => worker.dispatch(message));
    worker.postMessage.mockImplementation((message) => page.dispatch(message));

    const client = startTransport(createDriver(page), { metrics: collectTransportMetrics });
    const provider = startTransport(createDriver(worker), { metrics: collectTransportMetrics });
    const service = new WorkerChannel(provider, { ...NO_CHECKS, routers: [new Echoer()] });
    const channel = new PageChannel(client, NO_CHECKS);

    onTestFinished(() => service.close());
    await expect(channel.send(new Shout({ text: 'first' }))).resolves.toBe('first');
    await expect(channel.send(new Shout({ text: 'second' }))).resolves.toBe('second');
    await Promise.all([client.drain(), provider.drain()]);
    for (const transport of [client, provider]) {
      const metrics = getTransportMetrics(transport)!.read();

      expect(transport.endReason).toBeUndefined();
      expect(metrics.recordsSubmitted).toBeGreaterThan(0);
      expect(metrics.recordsCompleted).toBe(metrics.recordsSubmitted);
      expect(metrics.submissionFailures).toBe(0);
    }
  });

  it('should_accept_a_synchronous_handshake_receipt', async () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();

    target.postMessage.mockImplementationOnce(() => target.dispatch(BATCH_RECEIVED));

    const transport = startTransport(createDriver(target), {
      security: createSecurity(batch),
      metrics: collectTransportMetrics
    });

    expect(transport.endReason).toBeUndefined();
    await transport.drain();
    expect(getTransportMetrics(transport)!.read()).toMatchObject({ recordsCompleted: 1, submissionFailures: 0 });
  });

  it('should_report_a_failed_post_after_a_synchronous_receipt', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();

    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(BATCH_RECEIVED);
      throw new Error('transfer failed');
    });

    const transport = startTransport(createDriver(target), {
      security: createSecurity(batch),
      metrics: collectTransportMetrics
    });

    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read()).toMatchObject({
      recordsCompleted: 0,
      submissionFailures: 1,
      failureCategory: 'write'
    });
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should_preserve_peer_shutdown_during_a_failed_post', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();

    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(BATCH_RECEIVED);
      target.dispatch([PORT_DISCONNECTED, ErrorCode.Panic]);
      throw new Error('transfer failed');
    });

    const transport = startTransport(createDriver(target), {
      security: createSecurity(batch),
      metrics: collectTransportMetrics
    });

    expect(transport.endReason).toBe(ErrorCode.Panic);
    expect(getTransportMetrics(transport)!.read()).toMatchObject({ recordsCompleted: 0, submissionFailures: 0 });
    expect(target.postMessage).toHaveBeenCalledOnce();
    expect(target.listeners.size).toBe(0);
  });

  it('should_observe_close_during_message_registration', () => {
    const { port1, port2 } = new MessageChannel();
    const add = port1.addEventListener.bind(port1);

    onTestFinished(() => {
      port1.close();
      port2.close();
    });
    vi.spyOn(port1, 'addEventListener').mockImplementation((type, listener) => {
      add(type, listener);
      if (type !== 'message') return;
      port1.dispatchEvent(new Event('close'));
    });

    const transport = startTransport(createDriver(port1));

    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
  });

  it.each(['start', 'message'])('should_only_disconnect_if_receive_ends_a_secure_transport_during_%s', async (step) => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);

    if (step === 'start') target.start.mockImplementationOnce(() => target.dispatch(batch));

    const transport = startTransport(driver, { security: createSecurity() });

    if (step === 'message') target.dispatch(batch);
    await Promise.resolve();
    driver.pause();
    driver.resume();
    expect(transport.endReason).toBe(ErrorCode.Insecure);
    expect(target.listeners.size).toBe(0);
    expect(target.postMessage.mock.calls).toEqual([[disconnection]]);
  });

  it('should_ignore_the_old_listener_and_disposer_after_reopening_inside_receive', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const receive = vi.fn();
    const completeWrite = vi.fn();
    const close = driver.open({
      handleDisconnect() {},
      receive() {
        close();
        driver.open({ receive, completeWrite, handleDisconnect() {} });
        driver.submit(batch, 7);
      }
    });
    const [oldListener] = target.listeners;

    target.dispatch(batch);
    oldListener!({ data: BATCH_RECEIVED });
    oldListener!({ data: batch });
    close();
    expect(target.listeners.size).toBe(1);
    expect(target.postMessage.mock.calls).toEqual([[disconnection], [batch, [batch.buffer]]]);
    expect(completeWrite).not.toHaveBeenCalled();
    target.dispatch(BATCH_RECEIVED);
    target.dispatch(batch);
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(7);
    expect(receive).toHaveBeenCalledOnce();
    expect(target.postMessage).toHaveBeenLastCalledWith(BATCH_RECEIVED);
  });

  it.each(['nested', 'paused'])('should_reject_a_second_%s_batch_until_the_first_is_acknowledged', (step) => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const handleDisconnect = vi.fn(() => driver.resume());
    const receive = vi.fn(() => {
      driver.pause();
      if (step !== 'nested') return;
      driver.resume();
      target.dispatch(batch);
    });
    const close = driver.open({ receive, handleDisconnect });

    target.dispatch(batch);
    if (step === 'paused') target.dispatch(batch);
    driver.resume();
    close();
    expect(receive).toHaveBeenCalledOnce();
    expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss);
    expect(target.postMessage.mock.calls).toEqual([[disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should_withhold_the_ack_and_ownership_until_receive_returns', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const disconnect = vi.fn();
    const replace = () => startTransport(createDriver(target));

    driver.open({
      handleDisconnect: disconnect,
      receive() {
        driver.pause();
        driver.resume();
        expect(target.postMessage).not.toHaveBeenCalled();
        expect(replace).toThrow('active transport');
      }
    });
    driver.setIdle(true);
    target.dispatch(batch);
    replace();
    expect(disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss);
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVED]]);
  });

  it('should_discard_a_paused_ack_when_write_completion_closes_the_subscription', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const close = driver.open({
      receive: () => driver.pause(),
      handleDisconnect() {},
      completeWrite: () => close()
    });

    target.dispatch(batch);
    driver.submit(batch, 1);
    target.dispatch(BATCH_RECEIVED);
    driver.resume();
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should_acknowledge_once_on_resume_then_allow_an_idle_handoff', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const replace = () => startTransport(createDriver(target));

    driver.open({ receive: () => driver.pause(), handleDisconnect() {} });
    driver.setIdle(true);
    target.dispatch(batch);
    expect(replace).toThrow('active transport');
    expect(target.postMessage).not.toHaveBeenCalled();
    driver.resume();
    driver.resume();
    replace();
    driver.pause();
    driver.resume();
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVED]]);
  });

  it.each(['message', 'close'])('should_not_echo_a_peer_%s_or_send_a_late_ack', (event) => {
    const batch = Uint8Array.of(1, 2);
    const { port1, port2 } = new MessageChannel();
    const driver = createDriver(port1);
    const post = vi.spyOn(port1, 'postMessage');
    const remove = vi.spyOn(port1, 'removeEventListener');
    const handleDisconnect = vi.fn(() => driver.resume());
    const close = driver.open({ receive: () => driver.pause(), handleDisconnect });

    try {
      port1.dispatchEvent(new MessageEvent('message', { data: batch }));
      if (event === 'close') port1.dispatchEvent(new Event('close'));
      else port1.dispatchEvent(new MessageEvent('message', { data: [PORT_DISCONNECTED, ErrorCode.Panic] }));
      close();
      driver.pause();
      driver.resume();
      expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(
        event === 'close' ? ErrorCode.ConnectionLoss : ErrorCode.Panic
      );
      expect(remove).toHaveBeenCalledWith('message', expect.any(Function));
      expect(remove).toHaveBeenCalledWith('close', expect.any(Function));
      expect(post).not.toHaveBeenCalled();
    } finally {
      port1.close();
      port2.close();
    }
  });

  it('should_release_both_listeners_and_ownership_even_when_unsubscribe_throws', () => {
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const { port1, port2 } = new MessageChannel();
    const driver = createDriver(port1);
    const remove = port1.removeEventListener.bind(port1);
    const unsubscribe = vi.spyOn(port1, 'removeEventListener').mockImplementationOnce((type, listener) => {
      remove(type, listener);
      throw new Error('unsubscribe failed');
    });
    const post = vi.spyOn(port1, 'postMessage');
    const close = driver.open({ receive() {}, handleDisconnect() {} });

    try {
      close();
      close();
      expect(unsubscribe).toHaveBeenCalledWith('message', expect.any(Function));
      expect(unsubscribe).toHaveBeenCalledWith('close', expect.any(Function));
      expect(post).toHaveBeenCalledExactlyOnceWith(disconnection);
      expect(startTransport(createDriver(port1)).endReason).toBeUndefined();
    } finally {
      port1.close();
      port2.close();
    }
  });

  it.each(['data', 'ack'])('should_end_a_pending_peer_write_when_the_%s_post_fails', async (step) => {
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const { port1, port2 } = new MessageChannel();

    onTestFinished(() => {
      port1.close();
      port2.close();
    });

    const local = startTransport(createDriver(port1), { metrics: collectTransportMetrics });
    const post = vi.spyOn(port1, 'postMessage');
    const peerPost = vi.spyOn(port2, 'postMessage');

    local.pauseReading();

    const peerDriver = createDriver(port2);
    const peer = startTransport(peerDriver, {
      security: createSecurity(Uint8Array.of(1, 0)),
      metrics: collectTransportMetrics
    });

    await vi.waitFor(() => expect(getTransportMetrics(local)!.read().recordsReceived).toBe(1));
    expect(peerDriver.isWritable).toBe(false);
    expect(peerDriver.getQueuedBytes()).toBeGreaterThan(0);

    const drain = peer.drain();

    post.mockImplementationOnce(() => {
      throw new Error('post failed');
    });
    if (step === 'data') new PageChannel(local, NO_CHECKS);
    else local.resumeReading();

    await expect(drain).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ConnectionLoss));
    expect(local.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(local)!.read()).toMatchObject({
      submissionFailures: step === 'data' ? 1 : 0,
      failureCategory: step === 'data' ? 'write' : undefined
    });
    expect(post).toHaveBeenCalledTimes(2);
    expect(post.mock.calls[0]![0]).toEqual(step === 'data' ? expect.any(Uint8Array) : BATCH_RECEIVED);
    expect(post).toHaveBeenLastCalledWith(disconnection);
    expect(peerPost).toHaveBeenCalledOnce();
    expect(peerDriver.getQueuedBytes()).toBe(0);
    expect(peerDriver.isWritable).toBe(true);
    expect(getTransportMetrics(peer)!.read()).toMatchObject({
      recordsCompleted: 0,
      submissionFailures: 0,
      failureCategory: undefined
    });
  });

  it('should_report_one_failed_transfer_even_if_the_disconnect_post_throws', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);

    target.postMessage.mockImplementation(() => {
      throw new Error('post failed');
    });

    const transport = startTransport(driver, { security: createSecurity(batch), metrics: collectTransportMetrics });

    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read().submissionFailures).toBe(1);
    expect(getTransportMetrics(transport)!.read().failureCategory).toBe('write');
    expect(driver.isWritable).toBe(true);
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.submit(batch, 2)).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    expect(target.listeners.size).toBe(0);
    expect(startTransport(createDriver(target)).endReason).toBeUndefined();
  });

  it.each(['immediate', 'resumed'])('should_end_locally_if_an_%s_ack_throws', (step) => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    target.postMessage.mockImplementationOnce(() => {
      throw new Error('ack failed');
    });
    if (step === 'resumed') transport.pauseReading();
    target.dispatch(batch);
    if (step === 'resumed') transport.resumeReading();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read().submissionFailures).toBe(0);
    expect(getTransportMetrics(transport)!.read().failureCategory).toBeUndefined();
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVED], [disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should_keep_ownership_through_the_last_post_and_ignore_stale_receipts_after_replacement', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const completeWrite = vi.fn();
    const open = () => driver.open({ receive() {}, completeWrite, handleDisconnect() {} });
    const close = open();
    const [listener] = target.listeners;
    const replace = vi.fn(open);

    driver.setIdle(true);
    target.postMessage
      .mockImplementationOnce(() => {
        throw new Error('transfer failed');
      })
      .mockImplementationOnce(() => {
        close();
        listener!({ data: BATCH_RECEIVED });
        replace();
      });

    expect(driver.submit(batch, 1)).toEqual(Submission.fail(ErrorCode.ConnectionLoss, 'write'));
    expect(replace.mock.results[0]).toMatchObject({ type: 'throw', value: expect.any(Error) });
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    open();
    expect(driver.submit(batch, 2)).toBe(Submission.PENDING);
    expect(driver.submit(batch, 3)).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    close();
    listener!({ data: BATCH_RECEIVED });
    expect(driver.isWritable).toBe(false);
    expect(completeWrite).not.toHaveBeenCalled();
    target.dispatch(BATCH_RECEIVED);
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(2);
  });

  it('should_preserve_peer_shutdown_during_a_throwing_post_without_echo_or_write_failure', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const handleDisconnect = vi.fn();

    driver.open({ receive() {}, handleDisconnect });
    target.postMessage.mockImplementationOnce(() => {
      target.dispatch([PORT_DISCONNECTED, ErrorCode.Panic]);
      throw new Error('closed');
    });
    expect(driver.submit(batch, 1)).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Panic);
    expect(target.postMessage).toHaveBeenCalledOnce();
  });

  it('should_propagate_receiver_errors_and_release_the_receive_guard', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const failure = new Error('receive failed');
    const receive = vi.fn().mockImplementationOnce(() => {
      throw failure;
    });

    driver.open({ receive, handleDisconnect() {} });
    expect(() => target.dispatch(batch)).toThrow(failure);
    expect(target.postMessage).not.toHaveBeenCalled();
    target.dispatch(batch);
    expect(target.postMessage).toHaveBeenCalledExactlyOnceWith(BATCH_RECEIVED);
  });

  it('should_preserve_a_disconnect_callback_error_if_ack_and_unsubscribe_both_throw', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const failure = new Error('disconnect failed');
    const handleDisconnect = vi.fn(() => {
      throw failure;
    });

    driver.open({ receive() {}, handleDisconnect });
    vi.spyOn(target, 'removeEventListener').mockImplementationOnce(() => {
      throw new Error('unsubscribe failed');
    });
    target.postMessage
      .mockImplementationOnce(() => {
        throw new Error('ack failed');
      })
      .mockImplementationOnce(() => {
        throw new Error('disconnect post failed');
      });
    expect(() => target.dispatch(batch)).toThrow(failure);
    expect(startTransport(createDriver(target)).endReason).toBeUndefined();
    target.dispatch(batch);
    expect(handleDisconnect).toHaveBeenCalledOnce();
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVED], [disconnection], [BATCH_RECEIVED]]);
  });

  it('should_preserve_callback_errors_from_synchronous_post_message_dispatch', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const failure = new Error('write callback failed');
    const handleDisconnect = vi.fn();

    driver.open({
      receive() {},
      handleDisconnect,
      completeWrite() {
        throw failure;
      }
    });
    driver.submit(batch, 1);
    target.postMessage.mockImplementationOnce(() => target.dispatch(BATCH_RECEIVED));
    expect(() => target.dispatch(batch)).toThrow(failure);
    expect(handleDisconnect).not.toHaveBeenCalled();
    expect(driver.isWritable).toBe(true);
  });

  it('should_propagate_a_receiver_error_through_both_posts_of_a_synchronous_reply', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECTED, ErrorCode.ConnectionLoss];
    const page = new TestTarget();
    const worker = new TestTarget();
    const client = createDriver(page);
    const provider = createDriver(worker);
    const failure = new Error('reply callback failed');
    const handleDisconnect = vi.fn();
    const reply = vi.fn(() => provider.submit(batch, 2));

    page.postMessage.mockImplementation((message) => worker.dispatch(message));
    worker.postMessage.mockImplementation((message) => page.dispatch(message));
    onTestFinished(
      client.open({
        handleDisconnect,
        receive() {
          throw failure;
        }
      })
    );
    onTestFinished(provider.open({ handleDisconnect, receive: reply }));
    expect(() => client.submit(batch, 1)).toThrow(failure);
    expect(reply.mock.results[0]).toEqual({ type: 'throw', value: failure });
    expect(handleDisconnect.mock.calls).toEqual([[ErrorCode.ConnectionLoss], [ErrorCode.ConnectionLoss]]);
    expect(client.getQueuedBytes() + provider.getQueuedBytes()).toBe(0);
    expect(page.postMessage).toHaveBeenCalledOnce();
    expect(worker.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
  });

  it('should_not_record_a_synchronous_peer_callback_exception_as_a_failed_write', () => {
    const batch = Uint8Array.of(1, 2);
    const page = new TestTarget();
    const worker = new TestTarget();
    const receive = vi.fn(() => {
      throw new Error('peer callback failed');
    });

    page.postMessage.mockImplementation((message) => worker.dispatch(message));
    onTestFinished(createDriver(worker).open({ receive, handleDisconnect() {} }));

    const transport = startTransport(createDriver(page), {
      security: createSecurity(batch),
      metrics: collectTransportMetrics
    });

    expect(receive).toHaveBeenCalledOnce();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read()).toMatchObject({
      recordsCompleted: 0,
      submissionFailures: 0,
      failureCategory: undefined
    });
  });

  it('should_release_the_port_after_a_synchronous_peer_disconnect_callback_throws', () => {
    const page = new TestTarget();
    const worker = new TestTarget();
    const failure = new Error('peer failed');
    const close = createDriver(page).open({ receive() {}, handleDisconnect() {} });

    page.postMessage.mockImplementation((message) => worker.dispatch(message));
    createDriver(worker).open({
      receive() {},
      handleDisconnect() {
        throw failure;
      }
    });
    expect(close).toThrow(failure);
    expect(page.listeners.size + worker.listeners.size).toBe(0);
    createDriver(page).dispose();
    createDriver(worker).dispose();
  });
});
