import { FailureCategory, ChannelError, Submission } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import { BATCH_RECEIVE_TAG, PORT_DISCONNECT_TAG } from '@typeport/duplex-local-messaging';
import { describe, expect, it, onTestFinished, vi } from 'vitest';

import { createDriver, startTransport } from './support/attach.js';
import { PageChannel, Shout } from '@typeport/duplex-test-support/fixtures/echo.client';
import { Echoer, NO_CHECKS } from './support/echo.js';
import { WorkerChannel } from '@typeport/duplex-test-support/fixtures/echo.provider';
import { collectTransportMetrics, getTransportMetrics } from './support/monitoring.js';
import { createSecurity } from './support/security.js';
import { TestTarget } from './support/target.js';

describe('port lifecycle', () => {
  it('should complete synchronous receipts without a callback', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const completeWrite = vi.fn();
    const close = driver.open({ receive() {}, handleDisconnect() {}, completeWrite });

    onTestFinished(close);
    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(BATCH_RECEIVE_TAG);
      target.dispatch(BATCH_RECEIVE_TAG);
    });
    expect(driver.submit(batch, 1)).toBe(Submission.COMPLETE);
    expect(completeWrite).not.toHaveBeenCalled();
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.submit(batch, 2)).toBe(Submission.PENDING);
    target.dispatch(BATCH_RECEIVE_TAG);
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(2);
  });

  it('should exchange requests over two synchronous ports', async () => {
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

  it('should accept a synchronous handshake receipt', async () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();

    target.postMessage.mockImplementationOnce(() => target.dispatch(BATCH_RECEIVE_TAG));

    const transport = startTransport(createDriver(target), {
      security: createSecurity(batch),
      metrics: collectTransportMetrics
    });

    expect(transport.endReason).toBeUndefined();
    await transport.drain();
    expect(getTransportMetrics(transport)!.read()).toMatchObject({ recordsCompleted: 1, submissionFailures: 0 });
  });

  it('should report a failed post after a synchronous receipt', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
    const target = new TestTarget();

    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(BATCH_RECEIVE_TAG);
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
      failureCategory: FailureCategory.Write
    });
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should preserve peer shutdown during a failed post', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();

    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(BATCH_RECEIVE_TAG);
      target.dispatch([PORT_DISCONNECT_TAG, ErrorCode.Panic]);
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

  it('should observe close during message registration', () => {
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

  it.each(['start', 'message'])('should only disconnect if receive ends a secure transport during %s', async (step) => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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

  it('should ignore the old listener and disposer after reopening inside receive', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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
    oldListener!({ data: BATCH_RECEIVE_TAG });
    oldListener!({ data: batch });
    close();
    expect(target.listeners.size).toBe(1);
    expect(target.postMessage.mock.calls).toEqual([[disconnection], [batch, [batch.buffer]]]);
    expect(completeWrite).not.toHaveBeenCalled();
    target.dispatch(BATCH_RECEIVE_TAG);
    target.dispatch(batch);
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(7);
    expect(receive).toHaveBeenCalledOnce();
    expect(target.postMessage).toHaveBeenLastCalledWith(BATCH_RECEIVE_TAG);
  });

  it.each(['nested', 'paused'])('should reject a second %s batch until the first is acknowledged', (step) => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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

  it('should withhold the ack and ownership until receive returns', () => {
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
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG]]);
  });

  it('should retain ownership until the outer receipt returns after a nested post', () => {
    const target = new TestTarget();
    const driver = createDriver(target);
    const disconnect = vi.fn();
    const replace = () => createDriver(target);
    const batch = Uint8Array.of(1);

    driver.open({ receive() {}, handleDisconnect: disconnect });
    driver.setIdle(true);
    target.postMessage.mockImplementationOnce(() => {
      target.dispatch(batch);
      expect(replace).toThrow('active transport');
    });
    target.dispatch(batch);
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG], [BATCH_RECEIVE_TAG]]);
    expect(disconnect).not.toHaveBeenCalled();
    replace().dispose();
    expect(disconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.ConnectionLoss);
  });

  it.each([false, true])('should preserve a pause across nested receipts (close: %s)', (close) => {
    const target = new TestTarget();
    const driver = createDriver(target);
    const batch = Uint8Array.of(1);
    const stop = driver.open({ receive() {}, handleDisconnect() {} });

    onTestFinished(stop);
    driver.setIdle(true);
    target.postMessage
      .mockImplementationOnce(() => target.dispatch(batch))
      .mockImplementationOnce(() => {
        driver.pause();
        target.dispatch(batch);
      });
    target.dispatch(batch);
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG], [BATCH_RECEIVE_TAG]]);
    expect(() => createDriver(target)).toThrow('active transport');
    if (close) stop();
    driver.resume();
    driver.resume();
    expect(target.postMessage.mock.calls.slice(2)).toEqual([
      [close ? [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss] : BATCH_RECEIVE_TAG]
    ]);
  });

  it('should preserve a pause when a nested receive callback throws during a post', () => {
    const target = new TestTarget();
    const driver = createDriver(target);
    const failure = new Error('nested receive');
    const receive = vi
      .fn()
      .mockImplementationOnce(() => {})
      .mockImplementationOnce(() => {
        driver.pause();
        throw failure;
      });
    const stop = driver.open({ receive, handleDisconnect() {} });

    onTestFinished(stop);
    driver.setIdle(true);
    target.postMessage.mockImplementationOnce(() => target.dispatch(Uint8Array.of(2)));
    expect(() => target.dispatch(Uint8Array.of(1))).toThrow(failure);
    expect(() => createDriver(target)).toThrow('active transport');
    target.dispatch(Uint8Array.of(3));
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG]]);
    driver.resume();
    driver.resume();
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG], [BATCH_RECEIVE_TAG]]);
  });

  it('should discard a paused ack when write completion closes the subscription', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const close = driver.open({
      receive: () => driver.pause(),
      handleDisconnect() {},
      completeWrite: () => close()
    });

    target.dispatch(batch);
    driver.submit(batch, 1);
    target.dispatch(BATCH_RECEIVE_TAG);
    driver.resume();
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should acknowledge once on resume then allow an idle handoff', () => {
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
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG]]);
  });

  it.each(['message', 'close'])('should not echo a peer %s or send a late ack', (event) => {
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
      else port1.dispatchEvent(new MessageEvent('message', { data: [PORT_DISCONNECT_TAG, ErrorCode.Panic] }));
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

  it('should release both listeners and ownership even when unsubscribe throws', () => {
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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

  it.each(['data', 'ack'])('should end a pending peer write when the %s post fails', async (step) => {
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
    const { port1, port2 } = new MessageChannel();

    onTestFinished(() => {
      port1.close();
      port2.close();
    });

    const local = startTransport(createDriver(port1), { metrics: collectTransportMetrics });
    const post = vi.spyOn(port1, 'postMessage');
    const peerPost = vi.spyOn(port2, 'postMessage');

    local.pause();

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
    else local.resume();

    await expect(drain).rejects.toEqual(ChannelError.createChannelEnd(ErrorCode.ConnectionLoss));
    expect(local.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(local)!.read()).toMatchObject({
      submissionFailures: step === 'data' ? 1 : 0,
      failureCategory: step === 'data' ? FailureCategory.Write : undefined
    });
    expect(post).toHaveBeenCalledTimes(2);
    expect(post.mock.calls[0]![0]).toEqual(step === 'data' ? expect.any(Uint8Array) : BATCH_RECEIVE_TAG);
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

  it('should report one failed transfer even if the disconnect post throws', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);

    target.postMessage.mockImplementation(() => {
      throw new Error('post failed');
    });

    const transport = startTransport(driver, { security: createSecurity(batch), metrics: collectTransportMetrics });

    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read().submissionFailures).toBe(1);
    expect(getTransportMetrics(transport)!.read().failureCategory).toBe(FailureCategory.Write);
    expect(driver.isWritable).toBe(true);
    expect(driver.getQueuedBytes()).toBe(0);
    expect(driver.submit(batch, 2)).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    expect(target.listeners.size).toBe(0);
    expect(startTransport(createDriver(target)).endReason).toBeUndefined();
  });

  it.each(['immediate', 'resumed'])('should end locally if an %s ack throws', (step) => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
    const target = new TestTarget();
    const driver = createDriver(target);
    const transport = startTransport(driver, { metrics: collectTransportMetrics });

    target.postMessage.mockImplementationOnce(() => {
      throw new Error('ack failed');
    });
    if (step === 'resumed') transport.pause();
    target.dispatch(batch);
    if (step === 'resumed') transport.resume();
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(getTransportMetrics(transport)!.read().submissionFailures).toBe(0);
    expect(getTransportMetrics(transport)!.read().failureCategory).toBeUndefined();
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG], [disconnection]]);
    expect(target.listeners.size).toBe(0);
  });

  it('should keep ownership through the last post and ignore stale receipts after replacement', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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
        listener!({ data: BATCH_RECEIVE_TAG });
        replace();
      });

    expect(driver.submit(batch, 1)).toEqual(Submission.fail(ErrorCode.ConnectionLoss, FailureCategory.Write));
    expect(replace.mock.results[0]).toMatchObject({ type: 'throw', value: expect.any(Error) });
    expect(target.postMessage.mock.calls).toEqual([[batch, [batch.buffer]], [disconnection]]);
    open();
    expect(driver.submit(batch, 2)).toBe(Submission.PENDING);
    expect(driver.submit(batch, 3)).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    close();
    listener!({ data: BATCH_RECEIVE_TAG });
    expect(driver.isWritable).toBe(false);
    expect(completeWrite).not.toHaveBeenCalled();
    target.dispatch(BATCH_RECEIVE_TAG);
    expect(completeWrite).toHaveBeenCalledExactlyOnceWith(2);
  });

  it('should preserve peer shutdown during a throwing post without echo or write failure', () => {
    const batch = Uint8Array.of(1, 2);
    const target = new TestTarget();
    const driver = createDriver(target);
    const handleDisconnect = vi.fn();

    driver.open({ receive() {}, handleDisconnect });
    target.postMessage.mockImplementationOnce(() => {
      target.dispatch([PORT_DISCONNECT_TAG, ErrorCode.Panic]);
      throw new Error('closed');
    });
    expect(driver.submit(batch, 1)).toEqual(Submission.fail(ErrorCode.ConnectionLoss));
    expect(handleDisconnect).toHaveBeenCalledExactlyOnceWith(ErrorCode.Panic);
    expect(target.postMessage).toHaveBeenCalledOnce();
  });

  it('should propagate receiver errors and release the receive guard', () => {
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
    expect(target.postMessage).toHaveBeenCalledExactlyOnceWith(BATCH_RECEIVE_TAG);
  });

  it('should preserve a disconnect callback error if ack and unsubscribe both throw', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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
    expect(target.postMessage.mock.calls).toEqual([[BATCH_RECEIVE_TAG], [disconnection], [BATCH_RECEIVE_TAG]]);
  });

  it('should preserve callback errors from synchronous post message dispatch', () => {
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
    target.postMessage.mockImplementationOnce(() => target.dispatch(BATCH_RECEIVE_TAG));
    expect(() => target.dispatch(batch)).toThrow(failure);
    expect(handleDisconnect).not.toHaveBeenCalled();
    expect(driver.isWritable).toBe(true);
  });

  it('should propagate a receiver error through both posts of a synchronous reply', () => {
    const batch = Uint8Array.of(1, 2);
    const disconnection = [PORT_DISCONNECT_TAG, ErrorCode.ConnectionLoss];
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

  it('should not record a synchronous peer callback exception as a failed write', () => {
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

  it('should release the port after a synchronous peer disconnect callback throws', () => {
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
